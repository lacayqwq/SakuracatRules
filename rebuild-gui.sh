#!/bin/zsh
set -euo pipefail

APP_DIR="$(cd "$(dirname "$0")" && pwd)"
(cd "$APP_DIR/src-tauri" && cargo build --offline)
echo "GUI 已重新构建。"
