# dockyrs — Guide

How the repository is laid out and how to work in it.

## Repository layout

```mermaid
flowchart TB
    Root[dockyrs/]
    Root --> Cargo[Cargo.toml - workspace]
    Root --> Docs[docs/]
    Root --> Crates[crates/]
    Root --> Assets[assets/]
    Root --> Readme[README.md]
    Root --> License[LICENSE]
    Root --> CI[.github/]

    Crates --> Bin[dockyrs/ - binary entrypoint]
    Crates --> Core[dock-core/]
    Crates --> Platform[dock-platform/]
    Crates --> Backends[dock-backends/]
    Crates --> Plugins[dock-plugins/]
    Crates --> UI[dock-ui/]
```

```
dockyrs/
├── Cargo.toml                # workspace manifest
├── docs/                     # design docs
├── crates/                   # workspace crates
├── assets/                   # icons, themes, default config
├── .github/workflows/        # CI (build/test/lint across OSes)
├── GUIDE.md                  # this file
├── README.md
└── LICENSE
```

## Crates

| Crate | Purpose | Depends on |
|---|---|---|
| `dockyrs` | Binary entrypoint, startup/wiring, single-instance lock | all |
| `dock-core` | State, config (TOML), layout model, themes, messages | `dock-platform` |
| `dock-platform` | The `Platform` trait and shared data types | — |
| `dock-backends` | Concrete `Platform` impls per OS, feature-gated | `dock-platform` |
| `dock-plugins` | wasmtime host, capability API, built-in widgets | `dock-core` |
| `dock-ui` | iced views, animations, overlay surfaces | `dock-core` |

### Backend feature flags

`dock-backends` gates each OS implementation behind a feature:
`linux-x11`, `linux-wayland`, `macos`, `windows`. The binary enables the matching
backend per target; unsupported OSes fail fast with a clear error.

## Docs

- `docs/requirements.md` — full feature scope (all features, no MVP split)
- `docs/tech-stack.md` — chosen stack and decisions
- `docs/architecture.md` — layers, platform trait, storage, isolation & security

## Assets

`assets/` holds default themes, icons, a sample config, and plugin examples.
