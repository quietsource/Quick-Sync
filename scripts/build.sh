#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$REPO_ROOT/.tools"
export CARGO_HOME="$TOOLS_DIR/cargo"
export CARGO_TARGET_DIR="$TOOLS_DIR/target"
BIN_DIR="$TOOLS_DIR/bin"

mkdir -p "$CARGO_HOME" "$CARGO_TARGET_DIR" "$BIN_DIR"

INSTALL=0
DEBUG_BUILD=0

for arg in "$@"; do
  case "$arg" in
    --install) INSTALL=1 ;;
    --debug) DEBUG_BUILD=1 ;;
    *) echo "Unknown option: $arg"; exit 2 ;;
  esac
done

cd "$REPO_ROOT"
if [ "$DEBUG_BUILD" -eq 1 ]; then
  echo "Building cpc (debug) with caches in .tools/..."
  cargo build
  BUILT_BIN="$CARGO_TARGET_DIR/debug/cpc"
else
  echo "Building cpc (release) with caches in .tools/..."
  cargo build --release
  BUILT_BIN="$CARGO_TARGET_DIR/release/cpc"
fi

cp "$BUILT_BIN" "$BIN_DIR/cpc"
chmod +x "$BIN_DIR/cpc"
echo "Staged binary: $BIN_DIR/cpc"

if [ "$INSTALL" -eq 1 ]; then
  INSTALL_DIR="${HOME}/.local/bin"
  mkdir -p "$INSTALL_DIR"
  cp "$BIN_DIR/cpc" "$INSTALL_DIR/cpc"
  chmod +x "$INSTALL_DIR/cpc"
  echo "Installed cpc to $INSTALL_DIR/cpc"
  if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
    echo "Note: Add '$INSTALL_DIR' to your PATH (e.g., export PATH=\"\$HOME/.local/bin:\$PATH\")"
  fi
fi
