#!/bin/sh
# Set the dockyrs version across the repository.
#
# Usage: scripts/set-version.sh <MAJOR.MINOR.PATCH> [--date YYYY-MM-DD]
#
# Updates:
#   - VERSION (root, semantic-version source of truth)
#   - Cargo.toml  [workspace.package] version
#   - CHANGELOG.md: moves [Unreleased] to [<version>] - <date>, adds a fresh
#     [Unreleased] section and updates the comparison links.
#
# Everything else (build metadata, manifests) derives from VERSION.
set -eu

if [ $# -lt 1 ]; then
  echo "usage: $0 <MAJOR.MINOR.PATCH> [--date YYYY-MM-DD]" >&2
  exit 2
fi

VERSION="$1"
shift

DATE="$(date -u +%Y-%m-%d)"
while [ $# -gt 0 ]; do
  case "$1" in
    --date)
      [ $# -ge 2 ] || { echo "--date needs a value" >&2; exit 2; }
      DATE="$2"
      shift 2
      ;;
    *)
      echo "unknown option: $1" >&2
      exit 2
      ;;
  esac
done

# Semantic version: MAJOR.MINOR.PATCH with optional pre-release/build.
if ! printf '%s' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$'; then
  echo "error: '$VERSION' is not a semantic version (expected MAJOR.MINOR.PATCH)" >&2
  exit 2
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

printf '%s\n' "$VERSION" > "$ROOT/VERSION"
echo "VERSION -> $VERSION"

# Update the workspace package version in Cargo.toml (only the
# [workspace.package] `version = "..."` line).
perl -0pi -e 's/(\[workspace\.package\]\n(?:[^\[]*\n)*?version = ")[^"]*(")/${1}'"$VERSION"'${2}/' "$ROOT/Cargo.toml"
echo "Cargo.toml [workspace.package] version -> $VERSION"

# CHANGELOG: promote [Unreleased] -> [<version>] - <date> and add a fresh
# [Unreleased] section above it.
if [ -f "$ROOT/CHANGELOG.md" ]; then
  perl -0pi -e '
    s/## \[Unreleased\]\n\n/## [Unreleased]\n\n## ['"$VERSION"'\] - '"$DATE"'\n\n/;
  ' "$ROOT/CHANGELOG.md"
  # Point the [Unreleased] comparison at the new tag.
  perl -0pi -e '
    s/\[Unreleased\]: \S+/[Unreleased]: https:\/\/github.com\/mahmadmujtaba\/dockyrs\/compare\/v'"$VERSION"'...HEAD/;
    s/(## \['"$VERSION"'\] - [^\n]*\n)/$1/;
  ' "$ROOT/CHANGELOG.md"
  echo "CHANGELOG.md -> [$VERSION] - $DATE"
fi

echo "Done. Review the CHANGELOG entry, then commit and tag:"
echo "  git commit -am 'chore(release): $VERSION'"
echo "  git tag -a v$VERSION -m 'Release $VERSION'"
echo "  git push origin main --follow-tags"
