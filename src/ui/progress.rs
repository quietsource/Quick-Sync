use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};

const SPINNER_TICKS: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Lock-free counters updated by worker threads during transfers or verification.
#[derive(Debug, Default)]
pub struct TransferCounters {
    pub total_files: AtomicU64,
    pub total_bytes: AtomicU64,
    pub files_done: AtomicU64,
    pub files_skipped: AtomicU64,
    pub files_verified: AtomicU64,
    pub bytes_done: AtomicU64,
    pub errors: AtomicU64,
}

/// Manages a professional, understated multi-line progress UI (spinner + progress bar).
pub struct ProgressUi {
    quiet: bool,
    multi: MultiProgress,
    spinner: ProgressBar,
    bar: Option<ProgressBar>,
    counters: Arc<TransferCounters>,
    stop_flag: Arc<AtomicBool>,
    ticker: Option<JoinHandle<()>>,
    started: Instant,
}

impl ProgressUi {
    /// Creates a new ProgressUi starting with an animated phase spinner.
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
            bar: None,
            counters: Arc::new(TransferCounters::default()),
            stop_flag: Arc::new(AtomicBool::new(false)),
            ticker: None,
            started: Instant::now(),
        }
    }

    pub fn counters(&self) -> Arc<TransferCounters> {
        Arc::clone(&self.counters)
    }

    pub fn set_phase(&self, msg: impl Into<String>) {
        self.spinner.set_message(msg.into());
    }

    /// Activates the determinate byte/file progress bar and starts a lightweight ~15Hz UI ticker.
    pub fn start_transfer_bar(&mut self, action_label: &str) {
        if self.bar.is_some() {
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
        });

        self.bar = Some(bar);
        self.ticker = Some(handle);
    }

    /// Stops the ticker and finishes both spinner and progress bar cleanly.
    pub fn finish(&mut self, final_message: &str) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.ticker.take() {
            let _ = handle.join();
        }
        if let Some(bar) = self.bar.take() {
            bar.finish_and_clear();
        }
        self.spinner.disable_steady_tick();
        if self.quiet {
            self.spinner.finish_and_clear();
        } else {
            self.spinner.set_style(
                ProgressStyle::with_template("✓ {msg}")
                    .unwrap(),
            );
            self.spinner.finish_with_message(final_message.to_string());
        }
    }

    pub fn finish_with_error(&mut self, msg: &str) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.ticker.take() {
            let _ = handle.join();
        }
        if let Some(bar) = self.bar.take() {
            bar.finish_and_clear();
        }
        self.spinner.disable_steady_tick();
        if self.quiet {
            self.spinner.finish_and_clear();
        } else {
            self.spinner.set_style(
                ProgressStyle::with_template("✗ {msg}")
                    .unwrap(),
            );
            self.spinner.finish_with_message(msg.to_string());
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

/// Formats bytes into a human-readable string (e.g., 1.24 GiB).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

/// Formats throughput in MB/s or GB/s.
pub fn format_speed(bytes: u64, secs: f64) -> String {
    if secs <= 0.0001 {
        return "—".to_string();
    }
    let mb_s = (bytes as f64 / (1024.0 * 1024.0)) / secs;
    if mb_s >= 1024.0 {
        format!("{:.2} GiB/s", mb_s / 1024.0)
    } else {
        format!("{mb_s:.2} MiB/s")
    }
}
