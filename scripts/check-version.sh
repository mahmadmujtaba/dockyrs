#!/bin/sh
# Verify that the version on the CI/ref tag matches VERSION and Cargo.toml.
#
# Usage: scripts/check-version.sh <tag>     # e.g. v0.1.0
#
# Exits non-zero on any mismatch. Used by the release workflow so a tag can
# never ship artifacts whose embedded version disagrees with the release.
set -eu

if [ $# -lt 1 ]; then
  echo "usage: $0 <tag>" >&2
  exit 2
fi

TAG="$1"
TAG_VERSION="${TAG#v}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
FILE_VERSION="$(tr -d '[:space:]' < "$ROOT/VERSION")"
CARGO_VERSION="$(perl -0ne 'print $1 if /\[workspace\.package\](?:(?!\[).)*?version = "([^"]+)"/s' "$ROOT/Cargo.toml")"

status=0
if [ "$TAG_VERSION" != "$FILE_VERSION" ]; then
  echo "error: tag '$TAG' (version '$TAG_VERSION') != VERSION '$FILE_VERSION'" >&2
  status=1
fi
if [ "$TAG_VERSION" != "$CARGO_VERSION" ]; then
  echo "error: tag '$TAG' (version '$TAG_VERSION') != Cargo.toml '$CARGO_VERSION'" >&2
  echo "       run scripts/set-version.sh $TAG_VERSION to sync them" >&2
  status=1
fi
if ! printf '%s' "$FILE_VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$'; then
  echo "error: VERSION '$FILE_VERSION' is not a semantic version" >&2
  status=1
fi
if [ "$status" -eq 0 ]; then
  echo "version OK: $TAG_VERSION"
fi
exit "$status"
