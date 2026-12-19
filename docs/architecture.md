# dockyrs — Architecture

High-level design for the cross-platform dock (Rust + iced, per-OS backends).

## 1. Design principles

- **Platform-agnostic core** — UI, state, config, and widget logic know nothing
  about OS specifics.
- **Single `Platform` boundary** — every OS capability is behind one trait, with
  one implementation per OS.
- **Unidirectional data flow** — iced's Message/Update/View model.
- **Fail-soft** — a misbehaving plugin or backend call must never crash the dock.
- **Config-driven** — behavior, layout, themes, and plugins are driven by TOML.

## 2. Layered structure

```mermaid
flowchart TB
    UI[UI Layer - iced] -->|Messages / Commands| Core[App Core]
    Core -->|Commands| PlatformTrait[Platform Trait]
    Core --> Plugins[Plugin Host - wasmtime]
    PlatformTrait --> Backends
    subgraph Backends[Per-OS Backends]
        macOS[macOS]
        Windows[Windows]
        X11[Linux/X11]
        Wayland[Linux/Wayland]
    end
```

## 3. Crates / module layout

```
dockyrs/
├── Cargo.toml                 # workspace
└── crates/
    ├── dock-core/             # state, config, layout, theme, messages
    ├── dock-platform/         # Platform trait + shared types
    ├── dock-backends/         # per-OS implementations (features: linux-x11, linux-wayland, macos, windows)
    ├── dock-plugins/          # WASM host, docklet API, built-in widgets
    ├── dock-ui/               # iced views, animations, overlay window
    └── dockyrs/               # binary entry point, wiring
```

## 4. Core: `Platform` trait (sketch)

```rust
pub trait Platform: Send + Sync {
    // Discovery
    fn list_apps(&self) -> Result<Vec<AppInfo>>;
    fn list_windows(&self) -> Result<Vec<WindowInfo>>;
    fn workspaces(&self) -> Result<WorkspaceState>;

    // Window actions
    fn focus_window(&self, id: WindowId) -> Result<()>;
    fn minimize_window(&self, id: WindowId) -> Result<()>;

    // App actions
    fn launch(&self, app: AppId) -> Result<()>;
    fn quit_app(&self, app: AppId) -> Result<()>;

    // System
    fn event_stream(&self) -> WindowEventStream; // open/close/focus/workspace changes
    fn register_hotkeys(&self, keys: &[Hotkey]) -> Result<()>;
    fn tray_items(&self) -> Result<Vec<TrayItem>>;
}
```

- **Events** flow *in* (app launched, window focused, workspace changed) and drive
  state updates; **commands** flow *out* to backends.
- Backends may emit events via a channel pumped on the tokio runtime.

## 5. State & update loop

- Single `AppState` owned by the core.
- iced `Message` variants for user actions and backend events.
- `update()` mutates state / emits platform commands; `view()` renders from state.
- A background **event pump** (tokio task) forwards OS + plugin events into iced.

```mermaid
flowchart LR
    OS[OS Event Pump] -->|events| Msg
    Plugin[Plugin Host] -->|events| Msg
    User[User Input] -->|actions| Msg
    Msg[Message] --> Update
    Update[update: AppState] --> View
    View[view: render] --> Surface[Dock Surface]
    Update -->|commands| Backend[Platform Backends]
```

## 6. Rendering & windowing

- iced renders the dock in a **transparent, borderless, always-on-top overlay
  window** per monitor.
- Themes: colors, blur, transparency, icon size, spacing; DPI-aware scaling.
- Animations: magnification, auto-hide, window previews, minimize transitions.
- Multi-monitor: one dock surface per display with per-display config.

## 7. Config

- TOML file, `serde`, hot-reload via file watcher (`notify`).
- Per-display sections, themes, pinned apps, widget list, plugin enables.

## 8. Plugin host

- `wasmtime` runtime; each docklet a WASM module with a declared host API
  (clock, battery, notifications, badges, etc.).
- Host API is capability-gated; failures isolated from the dock process.
- Built-in widgets can implement the same interface natively.

## 9. Storage

Paths are resolved per-OS via the `directories` crate (XDG / `Application Support` /
`%APPDATA%`).

| Data | Location | Format | Owner |
|---|---|---|---|
| Config | OS config dir | TOML | User-editable, hot-reloaded |
| Runtime state | OS data dir | JSON/TOML | App-managed |
| Cache | OS cache dir | binary/JSON | Disposable |
| Plugin data | app data dir, keyed by plugin id | plugin-defined | Plugin |

- **Config**: themes, pinned apps, layout, widget list, per-display settings.
- **State**: pinned order, last positions, badge cache, window↔app map, onboarding flag.
- **Plugin data**: per-docklet preferences and persisted state.
- All writes atomic (write-temp-then-rename) to avoid corruption.

```mermaid
flowchart LR
    Config[Config - TOML] -->|hot reload| Core[App Core]
    State[Runtime State - JSON] <-->|read/write| Core
    Cache[Cache - disposable] <-->|read/write| Core
    PluginData[Plugin Data] <-->|read/write| PluginHost[Plugin Host]
    Core --> Paths[directories: OS paths]
    PluginHost --> Paths
```

## 10. Isolation & security

Goal: plugins can never crash, stall, or compromise the dock, and have minimal OS exposure.

### Plugin isolation

```mermaid
flowchart TB
    Main[Dock process]
    Host[Plugin Host]
    Wasm[Plugin WASM instance]
    Sys[Filesystem / Network / Processes]

    Main -->|capability API| Host
    Host -->|restricted syscalls only| Wasm
    Wasm -.x blocked| Sys

    subgraph Guards[Guardrails]
        Res[Resource limits: memory, fuel/cycles, timeouts]
        Cap[Capability tokens]
        Crash[Catch panic/trap -> disable plugin]
    end
```

- **WASM sandbox** — plugins run as `.wasm` under `wasmtime`; no raw OS access.
- **Capability-gated host API** — a plugin gets only the capabilities it declares
  (e.g. `clock.read`, `battery.read`, `badge.write`); everything else is denied.
  No filesystem, network, or process access by default.
- **Resource limits** — per-plugin memory cap, execution fuel/timeout so a
  spinning plugin can't stall the dock; enforcement on the host's own thread/task.
- **Crash containment** — traps/panics disable the plugin and surface an error;
  the dock keeps running. Plugins are restarted or disabled via config.
- **No shared mutable state** — plugins exchange messages with the core via a
  serialized boundary; no shared memory.
- **Plugin data** — only its own keyed subdir, via host API, never arbitrary paths.
- **Supply chain** — plugins distributed as signed/verified `.wasm`; the host can
  reject untrusted modules (signature/allowlist) if enabled.

### Host security

- **Least privilege** — request the minimal OS permissions needed (macOS
  Accessibility is the big one); keep sensitive calls behind the `Platform` trait.
- **Input validation** — all config (TOML) and plugin messages are validated and
  schema-checked before use; malformed input rejected, not panicked on.
- **No arbitrary code** — config can never execute code; plugins never get
  unrestricted paths.
- **Updates & signing** — release artifacts signed per-OS; macOS notarized.
- **Logging** — security-relevant failures (blocked capabilities, crashes) are
  logged without leaking sensitive data.

## 11. Key cross-cutting concerns

- **Threading**: UI on iced's event loop; OS integration + plugins on tokio;
  backends communicate via channels. No blocking on the UI thread.
- **Error handling**: backend/plugin errors are logged (`tracing`) and surfaced
  non-fatally.
- **Single instance**: OS-level lock; second launch forwards args.
- **Packaging**: per-OS installers; macOS signing/notarization for Accessibility.

## 12. Build sequencing

1. `dock-core` + `dock-platform` trait + `dock-ui` shell with mock backend.
2. Linux/Wayland backend (foreign-toplevel + EWMH/XWayland fallback; StatusNotifier tray).
3. Linux/X11 backend, then macOS, Windows.
4. Plugin host + built-in widgets.
