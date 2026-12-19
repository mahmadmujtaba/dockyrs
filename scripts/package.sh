#!/bin/sh
# Package a built dockyrs release for Linux or macOS.
#
# Usage:
#   scripts/package.sh <linux|macos> <target-triple> <version> <dist-dir> [binary]
#
# The binary defaults to target/<target>/release/dockyrs (or target/release/dockyrs
# for a host build). Produces in <dist-dir>:
#   dockyrs-<version>-<target>.tar.gz
#   dockyrs-<version>-<target>.tar.gz.sha256
set -eu

if [ $# -lt 4 ]; then
  echo "usage: $0 <linux|macos> <target-triple> <version> <dist-dir> [binary]" >&2
  exit 2
fi

OS="$1"
TARGET="$2"
VERSION="$3"
DIST="$4"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="${5:-}"

if [ -z "$BIN" ]; then
  if [ -x "$ROOT/target/$TARGET/release/dockyrs" ]; then
    BIN="$ROOT/target/$TARGET/release/dockyrs"
  else
    BIN="$ROOT/target/release/dockyrs"
  fi
fi
if [ ! -f "$BIN" ]; then
  echo "error: built binary not found: $BIN" >&2
  exit 1
fi

NAME="dockyrs-${VERSION}-${TARGET}"
STAGE="$DIST/$NAME"
rm -rf "$STAGE"
mkdir -p "$STAGE"

case "$OS" in
  linux)
    install -m 0755 "$BIN" "$STAGE/dockyrs"
    install -m 0644 "$ROOT/packaging/linux/dockyrs.desktop" "$STAGE/dockyrs.desktop"
    install -m 0644 "$ROOT/packaging/icon/dockyrs.svg" "$STAGE/dockyrs.svg"
    install -m 0755 "$ROOT/packaging/linux/install.sh" "$STAGE/install.sh"
    ;;
  macos)
    # dockyrs.app bundle (LSUIElement menu-bar app) + the CLI binary.
    APP="$STAGE/dockyrs.app"
    mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
    install -m 0755 "$BIN" "$APP/Contents/MacOS/dockyrs"
    install -m 0644 "$ROOT/packaging/icon/dockyrs.svg" "$APP/Contents/Resources/dockyrs.svg"
    sed "s/__VERSION__/$VERSION/g" "$ROOT/packaging/macos/Info.plist" \
      > "$APP/Contents/Info.plist"
    install -m 0755 "$BIN" "$STAGE/dockyrs"
    ;;
  *)
    echo "error: unsupported OS '$OS' (use linux or macos)" >&2
    exit 2
    ;;
esac

install -m 0644 "$ROOT/LICENSE" "$STAGE/LICENSE"
install -m 0644 "$ROOT/README.md" "$STAGE/README.md"
install -m 0644 "$ROOT/VERSION" "$STAGE/VERSION"

ARCHIVE="$DIST/$NAME.tar.gz"
tar -C "$DIST" -czf "$ARCHIVE" "$NAME"
rm -rf "$STAGE"

# Checksum (portable: sha256sum on Linux, shasum on macOS).
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$DIST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
else
  (cd "$DIST" && shasum -a 256 "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
fi

echo "Packaged: $ARCHIVE"
