# dockyrs — Guide

How the repository is laid out and how to work in it.

## Repository layout

```mermaid
flowchart TB
    Root[dockyrs/]
    Root --> Cargo[Cargo.toml - workspace]
    Root --> Version[VERSION - semver source of truth]
    Root --> Docs[docs/]
    Root --> Crates[crates/]
    Root --> Packaging[packaging/ - per-OS assets]
    Root --> Scripts[scripts/ - version + packaging]
    Root --> CI[.github/workflows/]
    Root --> Changelog[CHANGELOG.md]
    Root --> Contributors[CONTRIBUTORS.md]
    Root --> Readme[README.md]
    Root --> License[LICENSE]

    Crates --> Bin[dockyrs/ - binary entrypoint + build.rs]
    Crates --> Core[dock-core/]
    Crates --> Platform[dock-platform/]
    Crates --> Backends[dock-backends/]
    Crates --> Plugins[dock-plugins/]
    Crates --> UI[dock-ui/]
```

```
dockyrs/
├── Cargo.toml                    # workspace manifest + release profile
├── VERSION                       # semantic version (source of truth)
├── CHANGELOG.md                  # Keep a Changelog history
├── CONTRIBUTORS.md               # maintainers + how to contribute
├── docs/                         # design docs
├── crates/                       # workspace crates
│   └── dockyrs/
│       ├── build.rs              # embeds version/commit/target
│       └── src/main.rs
├── packaging/                    # release assets per OS
│   ├── icon/dockyrs.svg
│   ├── linux/                    # dockyrs.desktop, install.sh
│   ├── macos/Info.plist          # .app bundle template
│   └── windows/install.ps1
├── scripts/
│   ├── set-version.sh            # bump VERSION + Cargo.toml + CHANGELOG
│   ├── check-version.sh          # verify tag == VERSION == Cargo.toml (CI)
│   ├── package.sh                # Linux/macOS archive + sha256
│   └── package-windows.ps1       # Windows zip + sha256
├── .github/workflows/
│   ├── ci.yml                    # fmt, clippy, tests, version check
│   └── release.yml               # tag-driven build + GitHub Release
├── GUIDE.md                      # this file
├── README.md
└── LICENSE
```

## Crates

| Crate | Purpose | Depends on |
|---|---|---|
| `dockyrs` | Binary entrypoint, startup/wiring, single-instance lock, version metadata | all |
| `dock-core` | State, config (TOML), layout model, themes, messages, icons | `dock-platform` |
| `dock-platform` | The `Platform` trait and shared data types | — |
| `dock-backends` | Concrete `Platform` impls per OS, feature-gated | `dock-platform` |
| `dock-plugins` | wasmi WASM host, capability API, built-in widgets | `dock-core` |
| `dock-ui` | iced dock/launcher views, animations, overlay surfaces | `dock-core` |

### Backend feature flags

`dock-backends` gates each OS implementation behind a feature:
`linux-x11`, `linux-wayland`, `macos`, `windows`. The binary enables the matching
backend per target; unsupported OSes fail fast with a clear error. The `ui`
feature (on `dockyrs`/`dock-ui`) enables the iced windows.

```sh
# Linux (native Wayland with XWayland/EWMH fallback)
cargo build -p dockyrs --features "linux-wayland,ui"
# X11-only backend
cargo build -p dockyrs --features "linux-x11,ui"
# macOS / Windows (backend placeholders + UI)
cargo build -p dockyrs --features "macos,ui"
cargo build -p dockyrs --features "windows,ui"
```

## Build, test, lint

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets \
  --features "dock-backends/linux-wayland,dock-ui/ui,dock-plugins/wasm" -- -D warnings
cargo test --workspace --features "dock-backends/linux-wayland,dock-ui/ui"
cargo test -p dock-plugins --features wasm
```

Indentation is **2 spaces** (`rustfmt.toml`, `.editorconfig`).

## Release process

1. Bump the version (updates `VERSION`, `Cargo.toml` `[workspace.package]`, and
   promotes the `CHANGELOG.md` `[Unreleased]` section):
   ```sh
   scripts/set-version.sh 0.2.0
   ```
2. Review/edit `CHANGELOG.md`, commit (`chore(release): 0.2.0`), tag, push:
   ```sh
   git tag -a v0.2.0 -m "Release 0.2.0"
   git push origin main --follow-tags
   ```
3. `.github/workflows/release.yml` runs on the tag: it verifies the tag matches
   `VERSION`/`Cargo.toml`, builds release binaries on Linux/macOS/Windows,
   packages them (`scripts/package.sh`, `scripts/package-windows.ps1`), and
   publishes a GitHub Release with archives and `SHA256SUMS`.

The build (`crates/dockyrs/build.rs`) embeds the version, short commit SHA,
commit date and target triple, printed by `dockyrs --version`.

## CI notes

This repository is a **SHA-256 git repository** (`git rev-parse --show-object-format`
= `sha256`). GitHub Actions' `actions/checkout` can't fetch SHA-256 repositories
(it fetches by object id in a SHA-1 repo and fails with `couldn't find remote
ref`), so both workflows check out inline: they `git init --object-format=sha256`
and fetch the full ref by name (`+${REF}:refs/remotes/origin/checkout`), falling
back to SHA-1 if the repository is ever converted. Keep new commits/clones in
SHA-256 format (a SHA-1 clone can't push to this remote).

## Docs

- `docs/requirements.md` — full feature scope (all features, no MVP split)
- `docs/tech-stack.md` — chosen stack and decisions
- `docs/architecture.md` — layers, platform trait, storage, isolation & security
- `docs/cli.md` — command reference and scripting API
- `packaging/README.md` — release artifacts and packaging details
