# Quick Sync (`cpc`) & Quick Sync Files

**Quick Sync** is a blazing-fast, concurrent, data-safe file and folder copy, move, and sync engine written in Rust for **Windows** and **Linux**—shipped both as:

1. **Quick Sync Files (`quicksync-files`)** — A modern, frameless Windows 11 Fluent Design cross-platform file explorer powered directly in-process by the Quick Sync engine.
2. **Quick Sync CLI (`cpc`)** — A fast, scriptable command-line interface with rich progress bars, animated spinners, and BLAKE3 integrity verification.

---

## Highlights

### Quick Sync Files (Desktop App)
- **Seamless Windows 11 Acrylic Aesthetic**: Frameless window with native Windows Acrylic blur, flared-corner Chrome/Win11 tabs, pure neutral charcoal dark mode + system theme following, custom accent colors, and sleek 6px scrollbars.
- **Native Split-Pane Layouts in a Single Tab**: **Single**, **Side-by-Side (Left | Right)**, **Top / Bottom**, and **2×2 Cross Split** with smooth drag-to-resize handles (including center cross-drag) and independent pane navigation.
- **Everyday Actions Routed Through Quick Sync**: Right-click **Move to...** and **Copy to...** (with an in-app folder picker, BLAKE3 verify, and `--exclude` support), plus **Copy (`Ctrl+C`)**, **Cut (`Ctrl+X`)**, **Paste (`Ctrl+V`)**, **New Folder / New Text File**, **Pin to Home**, and **Colored Tags**.
- **Native OS Context Menu Integration**: Automatically loads registered Windows shell entries (e.g. *"Open with Code"*, Git Bash, Windows Terminal) and Linux `.desktop` actions right into the context menu.
- **Reversible Default File Manager Toggle (Windows)**: Route folder opens into Quick Sync Files via `HKCU` (no admin required, 100% reversible).
- **Dynamic Max-Core Threading**: Automatically scales worker threads to your host CPU's full logical core count.

### Quick Sync Engine & CLI (`cpc`)
- **Parallel Pre-Scan + Tiered Concurrent I/O**: Fast `jwalk` pre-scan locks in exact totals for smooth `0% → 100%` progress bars; concurrent worker pool for small files + lock-free positioned chunked I/O (`seek_read`/`seek_write` on Windows, `read_at`/`write_at` on Linux) for large files (`>= 8 MiB`).
- **Data Safety by Design**: Atomic temporary staging (`.cpc.tmp.*`), Windows `\\?\` long-path support (>260 chars), graceful `Ctrl+C` cleanup, and **mandatory BLAKE3 verification before deleting cross-drive `move` sources**.
- **Self-Contained `.tools/` Build Isolation**: All Rust build caches, `CARGO_HOME`, `target` artifacts, and staged binaries live inside `.tools/`.

---

## Quick Install (Installs Both Quick Sync Files + `cpc` CLI)

### Prerequisites (when building from source)
- [Rust toolchain](https://rustup.rs/) (`rustc` & `cargo`)
- [Node.js](https://nodejs.org/) or [Bun](https://bun.sh/)

### Windows (PowerShell)

```powershell
# Build & install Quick Sync Files + cpc CLI, add cpc to User PATH,
# create Start Menu entry, and register in Windows Apps & Features (Publisher: quietsource)
.\installer\install-windows.ps1

# Optional: also add a Desktop shortcut
.\installer\install-windows.ps1 -DesktopShortcut
```

**Uninstall on Windows**: Uninstall from **Windows Settings → Apps → Installed apps**, or run:
```powershell
.\installer\uninstall-windows.ps1
```

### Linux (Bash)

```bash
chmod +x ./installer/install-linux.sh ./installer/uninstall-linux.sh ./scripts/build.sh

# Build & install Quick Sync Files + cpc CLI to ~/.local/bin,
# add ~/.local/bin to PATH, and register .desktop app list entry
./installer/install-linux.sh
```

**Uninstall on Linux**:
```bash
~/.local/share/quicksync/uninstall.sh
```

---

## CLI Usage (`cpc`)

```powershell
# Copy files or folders concurrently
cpc copy D:\Media E:\Backup\Media
cpc cp -j 16 --verify ./src /mnt/fast/src

# Move across drives (BLAKE3 verified before deleting source; leaves .tools behind)
cpc move F:\Dystopia --exclude /.tools G:\Dystopia
cpc mv D:\Temp E:\Temp --no-verify

# One-way directory sync (optional --delete mirror mode, --checksum BLAKE3 diff)
cpc sync D:\Work E:\Backup\Work --delete
cpc sync ./src ./dst --checksum --dry-run

# Verify integrity between source and destination
cpc verify F:\Dystopia G:\Dystopia
cpc check F:\Dystopia G:\Dystopia --quick

# Benchmark drive-to-drive throughput
cpc bench F:\ G:\ --size-mb 256 --small-files 250

# System info & comprehensive help
cpc info
cpc help
cpc help move
```

---

## Workspace Layout

- `crates/quicksync-core` — Shared concurrent copy/move/sync/verify/bench Rust engine
- `crates/quicksync-cli` — `cpc` CLI binary
- `apps/quicksync-files` — Tauri v2 + React/TypeScript **Quick Sync Files** desktop app
- `installer/` — Cross-platform Windows & Linux installers and uninstallers
- `scripts/` — `.tools/`-isolated build scripts (`build.ps1`, `build.sh`)

## License

GNU General Public License v3.0 (GPL-3.0) — © `quietsource`. See [LICENSE](LICENSE) for details.
