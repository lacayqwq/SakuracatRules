#!/bin/zsh
set -euo pipefail

APP_DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="$APP_DIR/src-tauri/target/debug/proxy-rule-manager"

if [[ ! -x "$BIN" ]]; then
  echo "首次启动需要构建 GUI..."
  (cd "$APP_DIR/src-tauri" && cargo build --offline)
fi

exec "$BIN"
