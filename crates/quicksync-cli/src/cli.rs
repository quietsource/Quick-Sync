use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use quicksync_core::config::{ConflictPolicy as CoreConflictPolicy, EngineConfig};
use quicksync_core::platform::default_thread_count;

#[derive(Debug, Parser)]
#[command(
    name = "cpc",
    bin_name = "cpc",
    version,
    author,
    about = "Quick Sync (cpc) — Blazing-fast, concurrent, data-safe file & folder copy, move, and sync engine",
    long_about = "Quick Sync (cpc) is a cross-platform, multi-threaded file transfer engine written in Rust.\n\
It bypasses single-threaded shell/Explorer bottlenecks using parallel directory scanning,\n\
concurrent file workers, lock-free chunked large-file I/O, atomic staging, and BLAKE3 verification.",
    after_long_help = "EXAMPLES:\n  \
  cpc copy D:\\Media E:\\Backup\\Media                 Copy a folder concurrently\n  \
  cpc cp -j 16 --verify ./src /mnt/fast/src         Copy with 16 workers + BLAKE3 verify\n  \
  cpc move F:\\Dystopia --exclude /.tools G:\\Dystopia Move across drives, leaving .tools behind\n  \
  cpc sync ./photos E:\\photos --delete              Mirror source to destination\n  \
  cpc verify D:\\Media E:\\Backup\\Media               Verify integrity with BLAKE3\n  \
  cpc bench D:\\tmp E:\\tmp                           Benchmark drive-to-drive throughput\n  \
  cpc help copy                                     Detailed help & flags for 'copy'",
    arg_required_else_help = true,
    propagate_version = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Copy files or directories concurrently at maximum drive throughput
    #[command(
        visible_alias = "cp",
        after_long_help = "EXAMPLES:\n  \
  cpc copy file.iso E:\\ISOs\\\n  \
  cpc copy D:\\Games E:\\Games --threads 12 --verify\n  \
  cpc cp ./data /mnt/nvme/data --update --exclude '*.tmp' --exclude node_modules\n  \
  cpc copy ./src ./dst --dry-run\n\n\
DATA SAFETY:\n  \
  Files are written to temporary staging files (.cpc.tmp.*) and atomically renamed upon completion.\n  \
  Use --verify to validate every destination file with BLAKE3 after transfer."
    )]
    Copy(CopyArgs),

    /// Move files or directories (instant rename on same drive; verified copy + safe delete across drives)
    #[command(
        visible_alias = "mv",
        after_long_help = "EXAMPLES:\n  \
  cpc move D:\\Video.mkv E:\\Archive\\\n  \
  cpc mv F:\\Dystopia --exclude /.tools G:\\Dystopia\n  \
  cpc move ./a ./b --no-verify                      Skip BLAKE3 verify for raw speed\n\n\
DATA SAFETY:\n  \
  On the same volume, cpc uses an instant atomic rename.\n  \
  Across drives, cpc copies, flushes, and BLAKE3-verifies each file BEFORE deleting the source.\n  \
  If interrupted (Ctrl+C), unverified source files are never deleted."
    )]
    Move(MoveArgs),

    /// One-way high-speed directory synchronization (copies new/modified files, optional mirror delete)
    #[command(
        after_long_help = "EXAMPLES:\n  \
  cpc sync D:\\Work E:\\Backup\\Work\n  \
  cpc sync D:\\Work E:\\Backup\\Work --delete          Mirror destination (removes extraneous files)\n  \
  cpc sync ./src ./dst --checksum                   Compare files by BLAKE3 hash instead of size+mtime\n  \
  cpc sync ./src ./dst --delete --dry-run           Preview changes without modifying disk"
    )]
    Sync(SyncArgs),

    /// Verify integrity between source and destination trees using parallel BLAKE3 hashing
    #[command(
        visible_alias = "check",
        after_long_help = "EXAMPLES:\n  \
  cpc verify D:\\Media E:\\Backup\\Media\n  \
  cpc check ./src ./dst --quick                     Fast size + mtime check instead of BLAKE3\n  \
  cpc verify ./src ./dst --json                     Machine-readable verification report"
    )]
    Verify(VerifyArgs),

    /// Benchmark drive-to-drive or local I/O throughput and recommend optimal flags
    #[command(
        after_long_help = "EXAMPLES:\n  \
  cpc bench D:\\ E:\\\n  \
  cpc bench ./tmp_src ./tmp_dst --size-mb 256 --small-files 200\n\n\
NOTE:\n  \
  Creates temporary benchmark files inside a '.cpc_bench_*' directory and cleans them up automatically."
    )]
    Bench(BenchArgs),

    /// Display system info, detected CPU threads, engine defaults, and binary location
    #[command(
        after_long_help = "EXAMPLES:\n  \
  cpc info\n  \
  cpc info --json"
    )]
    Info(InfoArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ConflictArg {
    Overwrite,
    Skip,
    Update,
}

#[derive(Debug, Clone, Args)]
pub struct TransferCommonArgs {
    /// Number of concurrent worker threads (defaults to auto-detected optimal count)
    #[arg(short = 'j', long = "threads", value_name = "N")]
    pub threads: Option<usize>,

    /// Chunk size in MiB for parallel large-file I/O
    #[arg(long = "chunk-size", default_value_t = 4, value_name = "MIB")]
    pub chunk_size_mib: usize,

    /// Per-worker I/O buffer size in KiB
    #[arg(long = "buffer-size", default_value_t = 1024, value_name = "KIB")]
    pub buffer_size_kib: usize,

    /// File size threshold in MiB above which parallel chunked I/O is used
    #[arg(long = "large-threshold", default_value_t = 8, value_name = "MIB")]
    pub large_threshold_mib: usize,

    /// Conflict resolution policy when destination file already exists
    #[arg(long = "conflict", value_enum, default_value_t = ConflictArg::Overwrite)]
    pub conflict: ConflictArg,

    /// Shorthand for --conflict skip
    #[arg(long = "skip", conflicts_with_all = ["overwrite", "update"])]
    pub skip: bool,

    /// Shorthand for --conflict overwrite
    #[arg(long = "overwrite", conflicts_with_all = ["skip", "update"])]
    pub overwrite: bool,

    /// Shorthand for --conflict update (copy only newer or different-size files)
    #[arg(long = "update", short = 'u', conflicts_with_all = ["skip", "overwrite"])]
    pub update: bool,

    /// Only include files matching these glob patterns (repeatable)
    #[arg(long = "include", value_name = "GLOB")]
    pub include: Vec<String>,

    /// Exclude files/directories matching these glob patterns (repeatable; leading '/' anchors to root)
    #[arg(long = "exclude", value_name = "GLOB")]
    pub exclude: Vec<String>,

    /// Preserve source modification timestamps on destination files
    #[arg(long = "preserve-timestamps", default_value_t = true, action = clap::ArgAction::Set)]
    pub preserve_timestamps: bool,

    /// Number of retry attempts on transient I/O errors
    #[arg(long = "retries", default_value_t = 3, value_name = "N")]
    pub retries: u32,

    /// Preview what would be transferred without writing or deleting anything
    #[arg(long = "dry-run", short = 'n')]
    pub dry_run: bool,

    /// Suppress progress bars, spinners, and non-error output
    #[arg(long = "quiet", short = 'q')]
    pub quiet: bool,

    /// Emit machine-readable JSON summary to stdout upon completion
    #[arg(long = "json")]
    pub json: bool,
}

impl TransferCommonArgs {
    pub fn to_engine_config(&self, verify: bool) -> anyhow::Result<EngineConfig> {
        let conflict = if self.skip {
            CoreConflictPolicy::Skip
        } else if self.update {
            CoreConflictPolicy::Update
        } else if self.overwrite {
            CoreConflictPolicy::Overwrite
        } else {
            match self.conflict {
                ConflictArg::Overwrite => CoreConflictPolicy::Overwrite,
                ConflictArg::Skip => CoreConflictPolicy::Skip,
                ConflictArg::Update => CoreConflictPolicy::Update,
            }
        };

        EngineConfig {
            threads: self.threads.unwrap_or_else(default_thread_count).max(1),
            chunk_size: self.chunk_size_mib.max(1) * 1024 * 1024,
            buffer_size: self.buffer_size_kib.max(16) * 1024,
            large_file_threshold: (self.large_threshold_mib.max(1) as u64) * 1024 * 1024,
            conflict,
            verify,
            preserve_timestamps: self.preserve_timestamps,
            retries: self.retries,
            dry_run: self.dry_run,
            include: None,
            exclude: None,
        }
        .with_filters(&self.include, &self.exclude)
    }
}

#[derive(Debug, Clone, Args)]
pub struct CopyArgs {
    /// One or more source files or directories, followed by the destination path
    #[arg(required = true, action = clap::ArgAction::Append, value_name = "PATHS")]
    pub paths: Vec<PathBuf>,

    /// Verify every copied file with parallel BLAKE3 hashing
    #[arg(long = "verify")]
    pub verify: bool,

    #[command(flatten)]
    pub common: TransferCommonArgs,
}

#[derive(Debug, Clone, Args)]
pub struct MoveArgs {
    /// One or more source files or directories, followed by the destination path
    #[arg(required = true, action = clap::ArgAction::Append, value_name = "PATHS")]
    pub paths: Vec<PathBuf>,

    /// Skip BLAKE3 verification before deleting cross-drive sources (faster, less strict)
    #[arg(long = "no-verify")]
    pub no_verify: bool,

    #[command(flatten)]
    pub common: TransferCommonArgs,
}

#[derive(Debug, Clone, Args)]
pub struct SyncArgs {
    /// Source directory to sync from
    #[arg(value_name = "SOURCE")]
    pub source: PathBuf,

    /// Destination directory to sync to
    #[arg(value_name = "DEST")]
    pub dest: PathBuf,

    /// Delete extraneous files/directories in DEST that do not exist in SOURCE (mirror mode)
    #[arg(long = "delete")]
    pub delete: bool,

    /// Compare files using BLAKE3 checksums instead of size + modification time
    #[arg(long = "checksum", short = 'c')]
    pub checksum: bool,

    /// Verify every transferred file with BLAKE3 after copying
    #[arg(long = "verify")]
    pub verify: bool,

    #[command(flatten)]
    pub common: TransferCommonArgs,
}

#[derive(Debug, Clone, Args)]
pub struct VerifyArgs {
    /// Source file or directory
    #[arg(value_name = "SOURCE")]
    pub source: PathBuf,

    /// Destination file or directory to verify against SOURCE
    #[arg(value_name = "DEST")]
    pub dest: PathBuf,

    /// Quick mode: compare file sizes and timestamps instead of full BLAKE3 hashes
    #[arg(long = "quick")]
    pub quick: bool,

    /// Number of concurrent worker threads
    #[arg(short = 'j', long = "threads", value_name = "N")]
    pub threads: Option<usize>,

    /// Suppress progress bars and spinners
    #[arg(long = "quiet", short = 'q')]
    pub quiet: bool,

    /// Emit machine-readable JSON verification report
    #[arg(long = "json")]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct BenchArgs {
    /// Source directory (e.g., drive 1)
    #[arg(value_name = "SOURCE_DIR")]
    pub source_dir: PathBuf,

    /// Destination directory (e.g., drive 2)
    #[arg(value_name = "DEST_DIR")]
    pub dest_dir: PathBuf,

    /// Size of the large benchmark file in MiB
    #[arg(long = "size-mb", default_value_t = 128, value_name = "MIB")]
    pub size_mb: usize,

    /// Number of small files (64 KiB each) to benchmark concurrent small-file throughput
    #[arg(long = "small-files", default_value_t = 250, value_name = "N")]
    pub small_files: usize,

    /// Number of concurrent worker threads
    #[arg(short = 'j', long = "threads", value_name = "N")]
    pub threads: Option<usize>,

    /// Suppress progress bars and spinners
    #[arg(long = "quiet", short = 'q')]
    pub quiet: bool,

    /// Emit machine-readable JSON benchmark results
    #[arg(long = "json")]
    pub json: bool,
}

#[derive(Debug, Clone, Args)]
pub struct InfoArgs {
    /// Emit machine-readable JSON system & engine info
    #[arg(long = "json")]
    pub json: bool,
}
