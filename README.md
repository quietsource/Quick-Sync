# Copy Sync (`cpc`)

**Copy Sync (`cpc`)** is a blazing-fast, concurrent, data-safe file and folder copy, move, and sync CLI engine written in Rust for **Windows** and **Linux**.

It bypasses single-threaded shell/Explorer bottlenecks using parallel directory scanning, concurrent worker pools, lock-free chunked large-file I/O, atomic temporary staging, and parallel **BLAKE3** integrity verification.

---

## Features

- **Blazing-Fast Concurrent Engine**
  - Parallel pre-scan (`jwalk`) locks in exact total file count and byte size before transferring so progress bars climb smoothly from `0% → 100%` with accurate ETA.
  - **Tiered I/O**: Concurrent worker pool for small/medium files + multi-threaded **chunked parallel I/O** (`seek_read`/`seek_write` on Windows, `read_at`/`write_at` on Linux) for large files (`>= 8 MiB` by default).
  - Windows `FILE_FLAG_SEQUENTIAL_SCAN` hints and automatic `\\?\` extended-length path handling (no `MAX_PATH` 260-char failures).
- **Data Safety by Design**
  - Writes to temporary sibling files (`.cpc.tmp.*`) and atomically renames into place.
  - Cross-drive `move` **always** flushes and verifies destination integrity with **BLAKE3** before deleting the source file (unless `--no-verify` is explicitly passed).
  - Same-drive `move` uses instant atomic `rename`.
  - Graceful `Ctrl+C` cancellation cleans up partial temp files and never deletes unverified sources.
- **Professional Terminal UI**
  - Understated animated Braille spinners for scanning, comparing, verifying, cleanup, and benchmarking.
  - Clean progress bars showing percentage, bytes transferred/total, live throughput (`MiB/s` / `GiB/s`), file count, and ETA.
  - Respects `NO_COLOR`, non-TTY output, `--quiet`, and `--json` for scripting.
- **Self-Contained `.tools/` Build Isolation**
  - All Rust build caches, `CARGO_HOME`, `target` artifacts, and staged binaries stay inside `.tools/` within the project directory.

---

## Building & Installing to `PATH`

### Prerequisites
- [Rust toolchain](https://rustup.rs/) (`rustc` & `cargo`)

### Windows (PowerShell)

```powershell
# Build release binary into .tools\bin\cpc.exe
.\scripts\build.ps1

# Build AND install to %LOCALAPPDATA%\cpc\bin and add to User PATH
.\scripts\build.ps1 -Install
```

Open a new terminal and verify:
```powershell
cpc info
cpc help
```

### Linux (Bash)

```bash
# Make script executable (first time)
chmod +x ./scripts/build.sh

# Build release binary into .tools/bin/cpc
./scripts/build.sh

# Build AND install to ~/.local/bin/cpc
./scripts/build.sh --install
```

If `~/.local/bin` is not already in your `PATH`, add it to `~/.bashrc` or `~/.zshrc`:
```bash
export PATH="$HOME/.local/bin:$PATH"
```

Verify:
```bash
cpc info
cpc help
```

---

## Commands & Examples

### `cpc copy` (alias: `cp`)
Copy files or directories concurrently:
```powershell
# Windows
cpc copy D:\Media E:\Backup\Media
cpc cp D:\Games E:\Games -j 16 --verify
cpc copy F:\Project G:\Project --exclude /.tools --exclude node_modules
```
```bash
# Linux
cpc copy /mnt/drive1/media /mnt/drive2/media
cpc cp -j 16 --verify ./data /mnt/nvme/data
cpc copy ./project /mnt/backup/project --exclude /.tools --exclude '*.tmp'
```

### `cpc move` (alias: `mv`)
Move files or directories (instant rename on same volume; BLAKE3-verified copy + safe delete across drives):
```powershell
# Windows (auto-creates G:\Dystopia, preserves layout, leaves F:\Dystopia\.tools behind)
cpc move F:\Dystopia --exclude /.tools G:\Dystopia

# Raw speed without BLAKE3 verification
cpc mv D:\Temp E:\Temp --no-verify
```
```bash
# Linux
cpc move /mnt/ssd1/archive --exclude /.tools /mnt/ssd2/archive
cpc mv /mnt/ssd1/video.mkv /mnt/ssd2/videos/
```

### `cpc sync`
One-way high-speed directory synchronization:
```powershell
# Windows
cpc sync D:\Work E:\Backup\Work
cpc sync D:\Work E:\Backup\Work --delete        # Mirror mode (removes extraneous files in DEST)
cpc sync D:\Work E:\Backup\Work --checksum      # Compare by BLAKE3 hash instead of size+mtime
cpc sync D:\Work E:\Backup\Work --delete -n     # Dry-run preview
```
```bash
# Linux
cpc sync ~/work /mnt/backup/work --delete
cpc sync ~/work /mnt/backup/work --checksum --verify
```

### `cpc verify` (alias: `check`)
Verify integrity between source and destination trees using parallel BLAKE3 hashing:
```powershell
cpc verify F:\Dystopia G:\Dystopia
cpc check F:\Dystopia G:\Dystopia --quick       # Fast size + mtime check
cpc verify F:\Dystopia G:\Dystopia --json       # Machine-readable JSON report
```

### `cpc bench`
Benchmark drive-to-drive or local I/O throughput:
```powershell
# Windows
cpc bench F:\ G:\ --size-mb 256 --small-files 250
```
```bash
# Linux
cpc bench /mnt/drive1 /mnt/drive2 --size-mb 256 --small-files 250
```

### `cpc info` & `cpc help`
```powershell
cpc info                  # Show system cores, default threads, and binary path
cpc help                  # Top-level help
cpc help copy             # Detailed help, flags, and examples for 'copy'
cpc move --help           # Detailed help for 'move'
cpc sync -h               # Concise flag summary for 'sync'
```

---

## Common Flags

| Flag | Description |
| :--- | :--- |
| `-j, --threads <N>` | Number of concurrent worker threads (auto-detected by default) |
| `--chunk-size <MIB>` | Chunk size in MiB for parallel large-file I/O (default: `4`) |
| `--buffer-size <KIB>` | Per-worker I/O buffer size in KiB (default: `1024`) |
| `--large-threshold <MIB>` | File size threshold for parallel chunked I/O (default: `8`) |
| `--verify` | Verify every copied/synced file with BLAKE3 |
| `--no-verify` | (`move` only) Skip BLAKE3 check before deleting cross-drive sources |
| `--exclude <GLOB>` | Exclude files/folders (repeatable; leading `/` anchors to source root) |
| `--include <GLOB>` | Only include files matching pattern (repeatable) |
| `--overwrite` / `--skip` / `-u, --update` | Conflict resolution policy for existing destination files |
| `-n, --dry-run` | Preview operations without modifying disk |
| `-q, --quiet` | Suppress progress bars and spinners |
| `--json` | Output machine-readable JSON summary |

---

## Running Tests

```powershell
# Windows (keeps Cargo caches inside .tools/)
$env:CARGO_HOME = "$PWD\.tools\cargo"
$env:CARGO_TARGET_DIR = "$PWD\.tools\target"
cargo test
```
```bash
# Linux
CARGO_HOME="$PWD/.tools/cargo" CARGO_TARGET_DIR="$PWD/.tools/target" cargo test
```

## License

MIT
