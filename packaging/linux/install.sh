#!/bin/sh
# Install dockyrs for the current user (no root required).
#
# Usage: ./install.sh [path-to-dockyrs-binary]
#   Installs:
#     ~/.local/bin/dockyrs
#     ~/.local/share/applications/dockyrs.desktop
#     ~/.local/share/icons/hicolor/scalable/apps/dockyrs.svg
#
# Pass `--system` as the second argument to install into /usr/local for all
# users (requires sudo).
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="${1:-$HERE/dockyrs}"
MODE="${2:-user}"

if [ ! -f "$BIN" ]; then
  echo "install.sh: dockyrs binary not found at: $BIN" >&2
  echo "usage: $0 [path-to-dockyrs-binary] [--system]" >&2
  exit 1
fi

if [ "$MODE" = "--system" ]; then
  PREFIX="${PREFIX:-/usr/local}"
  BIN_DIR="$PREFIX/bin"
  APP_DIR="$PREFIX/share/applications"
  ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"
  SUDO="${SUDO:-sudo}"
else
  BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
  APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
  ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
  SUDO=""
fi

run() {
  if [ -n "$SUDO" ]; then $SUDO "$@"; else "$@"; fi
}

run mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
run install -m 0755 "$BIN" "$BIN_DIR/dockyrs"
run install -m 0644 "$HERE/dockyrs.desktop" "$APP_DIR/dockyrs.desktop"
run install -m 0644 "$HERE/dockyrs.svg" "$ICON_DIR/dockyrs.svg"

echo "Installed dockyrs to $BIN_DIR/dockyrs"
echo "Launch it from your application menu, or run: dockyrs --dock"
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Note: $BIN_DIR is not in your PATH." ;;
esac
