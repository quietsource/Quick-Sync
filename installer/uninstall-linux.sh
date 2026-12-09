#!/usr/bin/env bash
set -euo pipefail

echo "Uninstalling Quick Sync Files and Quick Sync CLI (cpc)..."

rm -f "${HOME}/.local/bin/cpc"
rm -f "${HOME}/.local/bin/quicksync-files"
rm -f "${HOME}/.local/share/applications/quicksync-files.desktop"
rm -f "${HOME}/.local/share/icons/hicolor/256x256/apps/quicksync-files.png"
rm -rf "${HOME}/.local/share/quicksync"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${HOME}/.local/share/applications" >/dev/null 2>&1 || true
fi

echo "Quick Sync Files has been uninstalled."
