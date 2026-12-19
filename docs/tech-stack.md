# dockyrs — Tech Stack

## Core stack

| Layer | Choice | Notes |
|---|---|---|
| Language | Rust (stable) | Single binary, memory-safe, cross-platform |
| UI / rendering | **iced** | Modern styled UI, theming, GPU rendering; chosen over egui for visual polish |
| Windowing | `winit` (via iced) | X11, Wayland, macOS, Windows |
| Config | `serde` + `toml` | Human-editable config file |
| Async / IPC | `tokio` | File watching, IPC, plugin runtime |
| Logging | `tracing` | Structured diagnostics |
| Plugins | `wasmtime` (WASM) — provisional | Sandboxed, portable; revisit vs. native libs |
| Packaging | GitHub Actions + `scripts/package*.sh/ps1` | Tag-driven builds; Linux tarball (desktop entry + installer), macOS `.app` bundle, Windows zip (PowerShell installer), SHA-256 checksums |

## Platform backends

Shared code + per-OS implementations behind a `Platform` trait
(app listing, window list/focus/minimize, workspaces, tray, hotkeys, badges).

- **macOS** — `objc2` / `core-foundation` (NSWorkspace, Accessibility APIs)
- **Windows** — `windows` crate (Win32 window enumeration, taskbar, tray, hotkeys)
- **Linux / X11** — `x11rb` EWMH (windows, workspaces) + StatusNotifier tray over D-Bus; shares the `.desktop` app index and EWMH/tray modules with Wayland
- **Linux / Wayland** — `wlr-foreign-toplevel-management` (wlroots compositors)
  with an EWMH-over-XWayland fallback (GNOME/KDE/Cinnamon) for window control
  and workspaces; StatusNotifierItem over D-Bus for the tray; no portable
  hotkey API on Wayland (portal GlobalShortcuts or compositor config required).

## Decisions

- UI framework: **iced** (decided)
- Language: **Rust** (decided)
- Config format: **TOML** (decided)
- Plugin model: WASM via `wasmtime` (provisional)
- Sequencing: Wayland first (primary), then X11
- macOS: notarization/signing required for Accessibility + updates
