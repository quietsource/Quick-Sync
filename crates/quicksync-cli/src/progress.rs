use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};
use quicksync_core::progress::{ProgressObserver, TransferCounters};

const SPINNER_TICKS: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub struct CliProgress {
    quiet: bool,
    multi: MultiProgress,
    spinner: ProgressBar,
    bar: Mutex<Option<ProgressBar>>,
    counters: Arc<TransferCounters>,
    stop_flag: Arc<AtomicBool>,
    ticker: Mutex<Option<JoinHandle<()>>>,
}

impl CliProgress {
    pub fn new(quiet: bool, initial_phase: &str) -> Self {
        let multi = if quiet {
            MultiProgress::with_draw_target(ProgressDrawTarget::hidden())
        } else {
            MultiProgress::new()
        };

        let spinner = multi.add(ProgressBar::new_spinner());
        spinner.set_style(
            ProgressStyle::with_template("{spinner:.cyan} {msg}")
                .unwrap()
                .tick_strings(SPINNER_TICKS),
        );
        spinner.set_message(initial_phase.to_string());
        if !quiet {
            spinner.enable_steady_tick(Duration::from_millis(80));
        }

        Self {
            quiet,
            multi,
            spinner,
            bar: Mutex::new(None),
            counters: Arc::new(TransferCounters::default()),
            stop_flag: Arc::new(AtomicBool::new(false)),
            ticker: Mutex::new(None),
        }
    }

    pub fn counters(&self) -> Arc<TransferCounters> {
        Arc::clone(&self.counters)
    }

    pub fn finish(&self, final_message: &str) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.ticker.lock().unwrap().take() {
            let _ = handle.join();
        }
        if let Some(bar) = self.bar.lock().unwrap().take() {
            bar.finish_and_clear();
        }
        self.spinner.disable_steady_tick();
        if self.quiet {
            self.spinner.finish_and_clear();
        } else {
            self.spinner
                .set_style(ProgressStyle::with_template("✓ {msg}").unwrap());
            self.spinner.finish_with_message(final_message.to_string());
        }
    }

    pub fn finish_with_error(&self, msg: &str) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.ticker.lock().unwrap().take() {
            let _ = handle.join();
        }
        if let Some(bar) = self.bar.lock().unwrap().take() {
            bar.finish_and_clear();
        }
        self.spinner.disable_steady_tick();
        if self.quiet {
            self.spinner.finish_and_clear();
        } else {
            self.spinner
                .set_style(ProgressStyle::with_template("✗ {msg}").unwrap());
            self.spinner.finish_with_message(msg.to_string());
        }
    }
}

impl ProgressObserver for CliProgress {
    fn on_phase(&self, phase: &str) {
        self.spinner.set_message(phase.to_string());
    }

    fn on_start_transfer(&self, action_label: &str) {
        let mut bar_slot = self.bar.lock().unwrap();
        if bar_slot.is_some() {
            return;
        }
        let bar = self.multi.add(ProgressBar::new(0));
        bar.set_style(
            ProgressStyle::with_template(
                "  {bar:36.cyan/dim} {percent:>3}% │ {bytes}/{total_bytes} │ {bytes_per_sec} │ {msg} │ ETA {eta}",
            )
            .unwrap()
            .progress_chars("━╸─"),
        );
        bar.set_message(format!("{action_label} 0/0 files"));

        let counters = Arc::clone(&self.counters);
        let stop = Arc::clone(&self.stop_flag);
        let bar_clone = bar.clone();
        let label = action_label.to_string();
        let quiet = self.quiet;

        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if !quiet {
                    let total_b = counters.total_bytes.load(Ordering::Relaxed);
                    let done_b = counters.bytes_done.load(Ordering::Relaxed);
                    let total_f = counters.total_files.load(Ordering::Relaxed);
                    let done_f = counters.files_done.load(Ordering::Relaxed)
                        + counters.files_skipped.load(Ordering::Relaxed);

                    bar_clone.set_length(total_b.max(done_b));
                    bar_clone.set_position(done_b);
                    bar_clone.set_message(format!("{label} {done_f}/{total_f} files"));
                }
                thread::sleep(Duration::from_millis(65));
            }
        });

        *bar_slot = Some(bar);
        *self.ticker.lock().unwrap() = Some(handle);
    }
}
