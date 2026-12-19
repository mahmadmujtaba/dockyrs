# dockyrs

A modern, cross-platform dock for **Linux (Wayland & X11)**, **macOS** and
**Windows**, written in Rust with [iced](https://iced.rs).

<img alt="dockyrs" src="packaging/icon/dockyrs.svg" width="96" height="96">

[![CI](https://github.com/mahmadmujtaba/dockyrs/actions/workflows/ci.yml/badge.svg)](https://github.com/mahmadmujtaba/dockyrs/actions/workflows/ci.yml)
[![Release](https://github.com/mahmadmujtaba/dockyrs/actions/workflows/release.yml/badge.svg)](https://github.com/mahmadmujtaba/dockyrs/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Features

- **Live dock**: transparent, borderless, always-on-top overlay anchored to any
  screen edge or corner; per-display position/theme; DPI-aware; auto-hide with a
  bottom-edge trigger strip.
- **Real app icons** resolved through the active GTK icon theme and its
  `Inherits=` chain, with a letter-tile fallback.
- **Interaction**: hover magnification (60fps eased), running indicator dots,
  notification badges, click-to-launch/focus, middle-click new window,
  right-click context menu (pin/unpin, new window, quit).
- **Window previews**: hover an app to see live window thumbnails with
  focus/minimize controls (`X11/XWayland GetImage` + `wlr-screencopy`).
- **Multi-window apps**: one dock item with a window count; clicking exposes the
  window list.
- **Workspaces**: switcher row in the dock (click to switch).
- **App switcher** overlay (Tab to open/cycle, Enter to confirm, Esc to cancel).
- **Drag & drop** reorder/pin with drop feedback; order persists.
- **Tray chips, clock and quick-toggle widgets**.
- **Configuration**: human-editable TOML (`~/.config/dockyrs/config.toml`) with
  live hot-reload; themes, icon packs, DPI scaling.
- **Plugins**: sandboxed WASM host (wasmi) with a capability-gated API.
- **Keyboard & CLI**: full keyboard navigation and a headless CLI/scripting
  surface (`--json`, `--inspect`, `--launcher`, …).

## Install

### From a release (recommended)

Download the archive for your platform from
[Releases](https://github.com/mahmadmujtaba/dockyrs/releases), verify its
SHA-256 against `SHA256SUMS`, then:

**Linux**

```sh
tar xzf dockyrs-<version>-x86_64-unknown-linux-gnu.tar.gz
cd dockyrs-<version>-x86_64-unknown-linux-gnu
./install.sh                # installs to ~/.local/bin + desktop entry + icon
dockyrs --dock
```

The Linux binary is built with native Wayland support and an XWayland/EWMH
fallback, so the same binary works on both Wayland and X11 sessions.

**macOS** — unzip the archive and drag `dockyrs.app` into `/Applications` (the
`dockyrs` binary beside it is the CLI).

**Windows** — unzip and run `install.ps1` in PowerShell, or run
`dockyrs.exe --dock` directly.

### From source

```sh
git clone https://github.com/mahmadmujtaba/dockyrs.git
cd dockyrs
cargo build --release -p dockyrs --features "linux-wayland,ui"   # Linux
./target/release/dockyrs --dock --config ~/.config/dockyrs/config.toml
```

Feature flags for the binary: `linux-wayland`, `linux-x11`, `macos`, `windows`,
and `ui` (the iced dock/launcher window). See `packaging/README.md` for the
per-platform build and packaging details.

## Usage

```sh
dockyrs --dock                 # run the dock (holds the single-instance lock)
dockyrs --inspect              # print backend capabilities, apps, windows, workspaces, tray
dockyrs --json                 # machine-readable state snapshot
dockyrs --launcher             # open the searchable app launcher window
dockyrs --theme light          # change theme (persisted; hot-reloads a running dock)
dockyrs --pinned               # list pinned apps
dockyrs --version              # dockyrs 0.1.0 (<commit>, <date>, <target>)
```

Every CLI command except `--dock` runs headlessly, prints its result and exits.

The full command reference is in [`docs/cli.md`](docs/cli.md).

## Documentation

| Doc | Contents |
|---|---|
| [`docs/requirements.md`](docs/requirements.md) | Every feature with acceptance criteria and status |
| [`docs/architecture.md`](docs/architecture.md) | Layers, platform trait, storage, isolation & security |
| [`docs/tech-stack.md`](docs/tech-stack.md) | Stack choices and decisions |
| [`docs/cli.md`](docs/cli.md) | CLI & scripting API |
| [`GUIDE.md`](GUIDE.md) | Repository layout and how to work in it |
| [`packaging/README.md`](packaging/README.md) | Release artifacts and packaging |

## Versioning

dockyrs follows [Semantic Versioning](https://semver.org/). The
[`VERSION`](VERSION) file at the repository root is the source of truth; the
build embeds it (plus commit and target) so `dockyrs --version` always reports
exactly what is running. Release notes live in [`CHANGELOG.md`](CHANGELOG.md),
and releases are created by pushing a `vMAJOR.MINOR.PATCH` tag.

To prepare a release:

```sh
scripts/set-version.sh 0.2.0
# review CHANGELOG.md, commit, then:
git tag -a v0.2.0 -m "Release 0.2.0" && git push origin main --follow-tags
```

## Contributing

See [`CONTRIBUTORS.md`](CONTRIBUTORS.md). Keep the tree formatted (2-space
indent, `cargo fmt --all`), clippy-clean and tests green.

## License

[MIT](LICENSE) © M Ahmad Mujtaba
