#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$REPO_ROOT/.tools"
export CARGO_HOME="$TOOLS_DIR/cargo"
export RUSTUP_HOME="$TOOLS_DIR/rustup"
export CARGO_TARGET_DIR="$TOOLS_DIR/target"
export BUN_INSTALL="$TOOLS_DIR/bun"
export PATH="$CARGO_HOME/bin:$BUN_INSTALL/bin:$PATH"
BIN_DIR="$TOOLS_DIR/bin"
APP_DIR="$REPO_ROOT/apps/quicksync-files"

mkdir -p "$CARGO_HOME" "$CARGO_TARGET_DIR" "$BIN_DIR"

if ! command -v cargo >/dev/null 2>&1; then
  echo "Installing Rust toolchain into $TOOLS_DIR..."
  mkdir -p "$TOOLS_DIR/dl"
  curl -fsSL https://sh.rustup.rs -o "$TOOLS_DIR/dl/rustup.sh"
  sh "$TOOLS_DIR/dl/rustup.sh" -y --no-modify-path --profile minimal
fi

INSTALL=0
DEBUG_BUILD=0
CLI_ONLY=0

for arg in "$@"; do
  case "$arg" in
    --install) INSTALL=1 ;;
    --debug) DEBUG_BUILD=1 ;;
    --cli-only) CLI_ONLY=1 ;;
    *) echo "Unknown option: $arg"; exit 2 ;;
  esac
done

PROFILE_DIR="release"
CARGO_FLAGS="--release"
if [ "$DEBUG_BUILD" -eq 1 ]; then
  PROFILE_DIR="debug"
  CARGO_FLAGS=""
fi

cd "$REPO_ROOT"
echo "Building Quick Sync CLI (cpc)..."
cargo build -p quicksync-cli $CARGO_FLAGS
cp "$CARGO_TARGET_DIR/$PROFILE_DIR/cpc" "$BIN_DIR/cpc"
chmod +x "$BIN_DIR/cpc"
echo "Staged CLI: $BIN_DIR/cpc"

if [ "$CLI_ONLY" -eq 0 ]; then
  if ! command -v bun >/dev/null 2>&1 && ! command -v npm >/dev/null 2>&1; then
    echo "Installing Bun into $BUN_INSTALL..."
    curl -fsSL https://bun.sh/install | bash
  fi
  echo "Building Quick Sync Files frontend..."
  (
    cd "$APP_DIR"
    if command -v bun >/dev/null 2>&1; then
      [ -d node_modules ] || bun install
      bun run build
    else
      [ -d node_modules ] || npm install
      npm run build
    fi
  )
  echo "Building Quick Sync Files desktop binary..."
  cargo build -p quicksync-files $CARGO_FLAGS
  cp "$CARGO_TARGET_DIR/$PROFILE_DIR/quicksync-files" "$BIN_DIR/quicksync-files"
  chmod +x "$BIN_DIR/quicksync-files"
  echo "Staged App: $BIN_DIR/quicksync-files"
fi

if [ "$INSTALL" -eq 1 ]; then
  INSTALL_DIR="${HOME}/.local/bin"
  mkdir -p "$INSTALL_DIR"
  cp "$BIN_DIR/cpc" "$INSTALL_DIR/cpc"
  chmod +x "$INSTALL_DIR/cpc"
  if [ "$CLI_ONLY" -eq 0 ] && [ -f "$BIN_DIR/quicksync-files" ]; then
    cp "$BIN_DIR/quicksync-files" "$INSTALL_DIR/quicksync-files"
    chmod +x "$INSTALL_DIR/quicksync-files"
  fi
  echo "Installed Quick Sync to $INSTALL_DIR"
  if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
    echo "Note: Add '$INSTALL_DIR' to your PATH (e.g., export PATH=\"\$HOME/.local/bin:\$PATH\")"
  fi
fi
