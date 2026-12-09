#!/usr/bin/env bash
set -euo pipefail

APP_NAME="Quick Sync Files"
APP_VERSION="0.2.0"
AUTHOR="quietsource"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$REPO_ROOT/.tools/bin"
ICON_SRC="$REPO_ROOT/apps/quicksync-files/src-tauri/icons/icon.png"

if [ ! -f "$BIN_SRC/cpc" ] || [ ! -f "$BIN_SRC/quicksync-files" ]; then
  echo "Binaries not found in .tools/bin — building release binaries first..."
  "$REPO_ROOT/scripts/build.sh"
fi

INSTALL_BIN="${HOME}/.local/bin"
SHARE_DIR="${HOME}/.local/share/quicksync"
ICON_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
APPS_DIR="${HOME}/.local/share/applications"

mkdir -p "$INSTALL_BIN" "$SHARE_DIR" "$ICON_DIR" "$APPS_DIR"

echo "Installing $APP_NAME v$APP_VERSION ($AUTHOR)..."

# 1. Install binaries
cp "$BIN_SRC/cpc" "$INSTALL_BIN/cpc"
cp "$BIN_SRC/quicksync-files" "$INSTALL_BIN/quicksync-files"
chmod +x "$INSTALL_BIN/cpc" "$INSTALL_BIN/quicksync-files"
echo "  + Installed cpc and quicksync-files to $INSTALL_BIN"

# 2. Install icon & uninstaller
if [ -f "$ICON_SRC" ]; then
  cp "$ICON_SRC" "$ICON_DIR/quicksync-files.png"
fi
cp "$REPO_ROOT/installer/uninstall-linux.sh" "$SHARE_DIR/uninstall.sh"
chmod +x "$SHARE_DIR/uninstall.sh"

# 3. Create freedesktop .desktop application list entry
cat > "$APPS_DIR/quicksync-files.desktop" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Quick Sync Files
GenericName=File Manager
Comment=Blazing-fast concurrent file explorer powered by Quick Sync (by quietsource)
Exec=$INSTALL_BIN/quicksync-files %U
Icon=quicksync-files
Terminal=false
Categories=System;FileManager;Utility;
MimeType=inode/directory;
StartupNotify=true
X-Author=$AUTHOR
X-AppVersion=$APP_VERSION
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi
echo "  + Registered application entry: $APPS_DIR/quicksync-files.desktop"

# 4. Ensure ~/.local/bin is in PATH
if [[ ":$PATH:" != *":$INSTALL_BIN:"* ]]; then
  for rc in "${HOME}/.bashrc" "${HOME}/.zshrc"; do
    if [ -f "$rc" ] && ! grep -q 'HOME/.local/bin' "$rc"; then
      echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$rc"
      echo "  + Added ~/.local/bin to PATH in $rc"
    fi
  done
fi

echo ""
echo "Installation complete!"
echo "  • Launch from your application launcher: $APP_NAME"
echo "  • CLI available in any new terminal: cpc help"
echo "  • Uninstall anytime with: $SHARE_DIR/uninstall.sh"
