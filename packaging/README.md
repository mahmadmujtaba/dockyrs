# Packaging

Release artifacts for dockyrs are built by `.github/workflows/release.yml` on
every semantic-version tag (`vMAJOR.MINOR.PATCH`). This folder holds the
per-platform packaging assets that workflow uses.

```
packaging/
├── icon/
│   └── dockyrs.svg         # app icon (Linux hicolor + macOS bundle)
├── linux/
│   ├── dockyrs.desktop     # freedesktop launcher entry
│   └── install.sh          # per-user (or --system) installer
├── macos/
│   └── Info.plist          # template for dockyrs.app (__VERSION__ substituted)
├── windows/
│   └── install.ps1         # per-user installer + Start Menu shortcut
└── README.md
```

## Artifacts produced per release

| Platform | Archive | Contents |
|---|---|---|
| Linux x86_64 | `dockyrs-<version>-x86_64-unknown-linux-gnu.tar.gz` | `dockyrs`, `dockyrs.desktop`, `dockyrs.svg`, `install.sh`, `LICENSE`, `README.md`, `VERSION` |
| macOS (universal) | `dockyrs-<version>-universal-apple-darwin.tar.gz` | `dockyrs.app/` bundle + `dockyrs` CLI, `LICENSE`, `README.md`, `VERSION` |
| Windows x86_64 | `dockyrs-<version>-x86_64-pc-windows-msvc.zip` | `dockyrs.exe`, `install.ps1`, `LICENSE`, `README.md`, `VERSION` |

Each archive is accompanied by a `.sha256` checksum file. The workflow also
generates a combined `SHA256SUMS`.

## Linux install

```sh
tar xzf dockyrs-<version>-x86_64-unknown-linux-gnu.tar.gz
cd dockyrs-<version>-x86_64-unknown-linux-gnu
./install.sh            # ~/.local/bin, desktop entry, icon
# or: sudo ./install.sh ./dockyrs --system
```

The Linux build is compiled with `--features linux-wayland,ui`: native Wayland
(`wlr-foreign-toplevel`, screencopy) with an XWayland/EWMH fallback, so one
binary runs on both Wayland and X11 sessions.

## macOS

Unpack and drag `dockyrs.app` to `/Applications`. The bundle is an
`LSUIElement` (menu-bar only) app; the `dockyrs` binary in the same folder is
the CLI (`--inspect`, `--json`, etc.).

## Windows

Unzip, then run `install.ps1` (or run `dockyrs.exe --dock` directly).

## Versioning

`VERSION` at the repository root is the semantic-version source of truth. The
release tag must match it (`v0.1.0` ↔ `0.1.0`); the workflow fails otherwise.
`crates/dockyrs/build.rs` embeds the version, short commit SHA, commit date and
target triple, printed by `dockyrs --version`.
