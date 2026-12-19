# Changelog

All notable changes to dockyrs are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-19

Initial public release: a cross-platform dock in Rust + iced with a Linux
Wayland/X11 backend pair, sandboxed WASM plugins, and a headless CLI/scripting
surface.

### Added

- **Platforms**
  - Linux Wayland backend: `.desktop` discovery, wlr-foreign-toplevel window
    control, EWMH/XWayland fallback (windows, workspaces), wlr-screencopy
    thumbnails, portal GlobalShortcuts, StatusNotifier tray.
  - Linux X11 backend: EWMH window/workspace control, `GetImage` previews,
    `XGrabKey` hotkeys, tray.
  - macOS `.app` and Windows Start Menu discovery/launch (backends are
    placeholders beyond app discovery).
- **Dock**
  - Live dock window: transparent, borderless, always-on-top overlay anchored
    to any screen edge or corner, DPI-aware, bottom-edge auto-hide strip.
  - Real app icons resolved through the active GTK icon theme and its
    `Inherits=` chain (PNG), with a letter-tile fallback.
  - Hover magnification, eased 60fps animations, running indicator dots,
    notification badges.
  - Hover previews with real window thumbnails and focus/minimize controls.
  - Multi-window grouping and an exposed window-list panel.
  - Right-click context menu (pin/unpin, new window, quit) persisted to TOML.
  - Drag-and-drop reorder/pin with drop-slot feedback and persistence.
  - Workspace switcher row and per-app window list.
  - App switcher overlay (Tab / Enter / Esc).
  - Tray chips, clock and quick-toggle widgets.
  - Keyboard navigation (arrows, Home/End, Enter/Space, Esc).
  - Config hot-reload: external edits (theme, pins, auto-hide) apply live.
- **Core & platform**
  - `Platform` trait boundary with per-OS feature-gated backends.
  - Pure `AppState` message/command model with TOML config persistence.
  - Themes + icon packs, per-display overrides, DPI scaling.
  - Single-instance lock, error recovery (`catch_unwind` around commands),
    metrics/stats and a frame-rate trace.
- **Plugins & scripting**
  - Sandboxed WASM plugin host (wasmi) with capability-gated host API.
  - `--json` state snapshot and a headless CLI covering every subsystem.
- **Packaging**
  - Release profile (LTO, size opt, stripped), `--version` metadata.
  - Linux tarball with desktop entry + installer, macOS `.app` bundle, Windows
    zip + PowerShell installer, SHA-256 checksums.
  - GitHub Actions CI and tag-driven release workflow.

[Unreleased]: https://github.com/mahmadmujtaba/dockyrs/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/mahmadmujtaba/dockyrs/releases/tag/v0.1.0
