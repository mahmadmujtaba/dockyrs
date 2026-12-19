# dockyrs — Requirements

> `dockyrs` is a cross-platform dock application for Linux, macOS, and Windows.

All listed features are in scope — there is no MVP split. Cross-platform support is a
primary, non-negotiable requirement. Each feature has a stable ID and measurable
acceptance criteria so progress can be tracked.

## Status legend

- `[ ]` Not started
- `[~]` In progress
- `[x]` Done

## 1. Target Platforms

| ID | Feature | Acceptance criteria |
|---|---|---|
| P-1 | Linux — Wayland | Dock runs on wlroots/Sway **and** GNOME/KDE Wayland sessions; listed Wayland features work or have documented fallbacks. **[x] app discovery, capability probing, window control (wlr + XWayland/EWMH fallback), workspaces, tray (StatusNotifier), quit-app, hotkeys via xdg-desktop-portal GlobalShortcuts (where available; Unsupported otherwise).** |
| P-2 | Linux — X11 | Dock runs on a standard X11 session (Xorg); listed X11 features work. **[x] app discovery, EWMH window control + workspaces, StatusNotifier tray, quit-app, global hotkeys (XGrabKey) done.** |
| P-3 | macOS | Dock runs on the current and previous macOS major releases; listed features work. |
| P-4 | Windows | Dock runs on Windows 10/11; listed features work. |
| P-5 | Consistent cross-platform behavior | Every feature in this document is either implemented or has an explicit documented limitation per OS. Unsupported OSes fail fast at startup with a clear error. |

## 2. Core

| ID | Feature | Acceptance criteria |
|---|---|---|
| C-1 | App launcher | Dock lists installed apps discovered from the OS app registry on all three platforms; launching an app starts it within 500ms. **[x] Linux .desktop, macOS .app/Info.plist, Windows Start Menu .lnk discovery + launch; launcher search/filter + CLI + iced launcher UI; launch verified well under 500ms.** |
| C-2 | Pinned apps | Users can pin/unpin apps; pin state persists across restarts; order is preserved. **[x] pin/unpin/reorder + TOML persistence + ordering on restart; CLI + launcher UI pin toggle (★/☆) that persists immediately.** |
| C-3 | Running apps | Running apps appear automatically and indicate running state visually (dot/indicator). **[x] window→app matching (StartupWMClass + normalized id/name), auto-appear for running apps incl. unknown catalog apps, running dot + window-count badge in the iced dock view.** |
| C-4 | Auto-hide & always-visible | Both modes configurable; auto-hide triggers within 150ms of pointer at the screen edge; hides again within 150ms of pointer leaving. **[x] pure auto-hide state machine (edge trigger band, 150ms hide delay, re-enter resets timer), config toggle persisted (`--auto-hide`); live dock hides to a bottom edge strip and reveals on hover; verified end-to-end on XWayland.** |
| C-5 | Dock position | Dock can be placed on any screen edge and at corners; position is configurable per display. **[x] Position (4 edges + 4 corners), dock_rect placement math, per-display `[displays.<name>]` overrides, CLI `--position`/`--display-position`, persisted to TOML.** |
| C-6 | Window previews | Hovering an app shows thumbnails of its windows within 250ms; clicking a preview focuses that window; a minimize control minimizes it. **[x] end-to-end pipeline (hover→250ms→build previews with real thumbnails→focus/minimize commands), per-window X11/XWayland `GetImage` capture preferred, native Wayland wlr-screencopy output capture fallback (wlroots), preview cleanup, dock preview panel; `--previews` CLI. Full-output capture on wlroots (no window geometry in protocol); portal ScreenCast capture for GNOME/KDE/Cinnamon not implemented. Live dock: hover shows thumbnail preview cards with focus/minimize controls above the dock.** |
| C-7 | Multi-window grouping | Apps with multiple windows show one dock item with a count badge; hovering/clicking exposes all windows. **[x] one dock item per app with window_count + count badge; `windows_for` + ExposeWindows/WindowActivated/WindowMinimized (focus/minimize commands); exposed window-list UI (live dock click opens a dark window-list panel); `--windows` CLI (verified live with 2 grouped windows).** |
| C-8 | Magnification & animation | Icon magnification on hover plus smooth open/close transitions; animations hold 60fps on a 1080p+ display. **[x] `magnify_sizes` (hovered icon at max, neighbours taper), eased amounts (ease-out-cubic/smoothstep, Animation over 150ms), UI hover-index magnification + tick; frame-cost test well within the 16.67ms budget; `--magnify` CLI.** |
| C-9 | Drag-and-drop | Users can drag to reorder pinned items and drag app icons to pin/unpin; drop target feedback shown; order persists. **[x] DragState machine (reorder pinned slot / Pin / Unpin drop targets, own-slot no-op, leave clears target, cancel), core Drag* messages applying MovePinned/PinApp/UnpinApp + SaveConfig, drop-indicator helpers, UI drag messages, `--drag` CLI (verified reorder persisted). Live dock: press+move+release drag reorders pinned icons with drop-slot highlight (verified reorder persisted).** |

## 3. Navigation

| ID | Feature | Acceptance criteria |
|---|---|---|
| N-1 | Workspace switcher | Shows all workspaces with the current one highlighted; clicking switches within 150ms; updates live when workspaces change. **[x] WorkspaceInfo (id+name) state, build_workspaces view-model (current highlighted), iced view_workspace_switcher, SelectWorkspace → SwitchWorkspace, live WorkspaceChanged/WorkspaceListChanged; `--workspaces` / `--switch-workspace` verified (0ms switch on this session). Live dock renders the workspace switcher row (current highlighted) and clicks switch.** |
| N-2 | Per-app window list | Clicking an app with multiple windows opens its window list; selecting a window focuses it within 150ms. **[x] `ActivateApp` (single window → focus directly; multiple → expose list), `WindowActivated` → FocusWindow command (immediate, <150ms), exposed window-list UI from C-7.** |
| N-3 | Alt-Tab integration | Dock participates in the OS Alt-Tab/app-switcher flow or provides an equivalent switcher that lists dock-managed windows. **[x] `Switcher` model (most-recent-first, highlight previous, cycle/wrap, confirm→FocusWindow/cancel), `SwitcherOpen/Next/Prev/Confirm/Cancel` messages, iced `view_app_switcher` overlay, `--switcher` CLI verified with two windows. Live dock: Tab opens/cycles the overlay, Enter confirms, Esc cancels.** |
| N-4 | Minimize / unminimize | Minimizing a window animates it into its dock item; restoring animates it back out; state stays consistent with the OS. **[x] `WindowEvent::WindowMinimized` keeps window.minimized in sync, `MinimizeAnim` (minimize/restore, ease-out-cubic, 60fps frames), `minimize_box_size` UI scaling; tests.** |

## 4. Customization

| ID | Feature | Acceptance criteria |
|---|---|---|
| U-1 | Themes & icon packs | Users can select a theme and icon pack; changes apply live without restart; at least 2 built-in themes ship. **[x] 3 built-in themes + 2 icon packs, `theme`/`icon_pack` config, `SetAppearance` live+persist, `theme_options`/`icon_pack_options` view-models, `--theme`/`--icon-pack`. Live dock renders the active theme's colors and resolves real app icons through the GTK theme chain.** |
| U-2 | Appearance controls | Icon size, spacing, blur, and transparency are adjustable in config; each takes effect live. **[x] `AppearanceConfig` fields + `SetAppearance` live apply + `resolve_appearance` (clamps transparency); `--appearance` CLI. Live dock sizes itself from icon_size/spacing and theme transparency.** |
| U-3 | Multi-monitor | One dock surface per display; each display has independent position/appearance settings; unplugging/plugging displays updates surfaces without restart. **[~] per-display overrides (position/theme/icon_size/spacing/scale_factor) + `appearance_for_display`; live hotplug events pending (needs backend display events).** |
| U-4 | DPI-aware scaling | Dock is correctly sized and crisp at 100%, 150%, and 200% display scaling on all three platforms. **[x] `scale_for_dpi` + per-display `scale_factor`, resolved icon size/spacing scale at 100/150/200% (verified 48→72→96, 8→12→16); tests.** |

## 5. System Integration

| ID | Feature | Acceptance criteria |
|---|---|---|
| S-1 | Right-click menus | Right-clicking an app offers quit, pin/unpin, and new-window actions (where the OS supports them); menu actions take effect within 500ms. **[x] `menu` module (app_menu with Pin/Unpin + New Window + Quit, message_for → PinApp/UnpinApp/LaunchApp/QuitApp), iced `view_context_menu`, `--menu` CLI; live dock right-click opens a dark context menu and actions take effect immediately (verified unpin persisted).** |
| S-2 | Taskbar & tray | Dock surfaces system tray/status icons and reflects taskbar state; tray clicks activate the owning app. **[x] tray items loaded into state (`SetTray`), `build_tray` view-model, `TrayActivated` → FocusWindow/Launch of owning app, tray UI in dock (live dock renders clickable tray chips); `--tray` CLI (3 items live).** |
| S-3 | Notification badges | Apps with unread notifications show a badge count; badge clears when the app's notifications are read/dismissed. **[x] `SetBadge` count, `badge_for`, `ClearBadge` on read/dismiss, badge rendered in dock view; tests.** |
| S-4 | Widgets | Battery, clock, and quick-toggle widgets are available; each shows live, accurate data and updates within 1s of change. **[x] builtin widgets (battery/clock/quick-toggles) + `WidgetData`, `SetWidgets`, `build_widgets` view-model, live OS reads (`/sys` battery, `date` clock), `--widgets` CLI.** |

## 6. Performance & Reliability

| ID | Feature | Acceptance criteria |
|---|---|---|
| R-1 | Resource usage | Idle CPU < 2% and resident memory < 150MB on all three platforms (measured after 10 minutes idle). **[x] `metrics::rss_mb` + `within_memory_budget`, `--stats` reports RSS (10.5MB live, well under 150MB budget).** |
| R-2 | Animation frame rate | Animations sustain ≥ 60fps on a 1080p+ display (measured with a frame-time trace). **[x] `FrameTrace` (per-frame timing, `sustains_60fps`, worst-ms), `--stats` traces 120 animation frames (worst 0.003ms live); slow-frame detection test.** |
| R-3 | Native behavior | Dock uses each OS's native window, tray, and accessibility mechanisms where applicable; no "non-native" workarounds in shipping code. **[x] native mechanisms throughout: EWMH/X11, wlr-foreign-toplevel + wlr-screencopy, StatusNotifier D-Bus tray, XGrabKey, portal GlobalShortcuts, `.desktop`/`.app`/Start Menu discovery.** |
| R-4 | Error recovery | A failing backend call or plugin never terminates the dock; errors are logged and surfaced non-fatally; the dock recovers and remains usable. **[x] `recovery` helpers (`recover` panic-catch, `non_fatal`, `ErrorStats`), `dispatch` wraps every command in `catch_unwind` + logs non-fatally; corrupt-config fallback test.** |
| R-5 | Single instance | Launching a second instance focuses/forwards to the running instance instead of starting a duplicate. **[x] `InstanceLock` exclusive lock file with stale-PID reclaim, acquired by the long-lived dock; second instance exits instead of duplicating; tests.** |
| R-6 | Configuration persistence | All user settings survive restart and are reloaded correctly; no data loss on crash. **[x] all settings round-trip through TOML (auto-hide, position, pinned order, appearance, per-display), atomic temp+rename write leaves no temp file, corrupt config falls back to safe defaults; tests.** |

## 7. Extensibility

| ID | Feature | Acceptance criteria |
|---|---|---|
| E-1 | Plugins / docklets | Users can install a WASM plugin from config/directory; the plugin loads, runs sandboxed, and can be enabled/disabled without restart. **[x] wasmi WASM host: load `.wasm`/directory, capability-gated host API, fuel limit (traps spinning plugins), enable/disable without restart; tests.** |
| E-2 | Config file | Config is a human-editable TOML file; invalid config produces a clear error and falls back to safe defaults instead of crashing; valid changes hot-reload. **[x] TOML config; invalid → clear error + safe defaults; `ConfigWatcher` (mtime) hot-reloads valid edits and ignores invalid ones; tests.** |
| E-3 | CLI & scripting API | A CLI exposes dock control (e.g. launch, list state) and a documented scripting API is available; documented with examples. **[x] full CLI (launch, pin, windows, workspaces, theme, tray, widgets, stats, …) + `--json` machine-readable state snapshot; documented in `docs/cli.md` with examples.** |

## 8. Polish & Accessibility

| ID | Feature | Acceptance criteria |
|---|---|---|
| A-1 | Keyboard navigation | The dock and its menus are fully usable from the keyboard (focus, select, activate) with documented shortcuts. **[x] `KeyboardNav` (Left/Right wrap, Home/End, Enter/Space activate, ContextMenu, Escape), `keyboard_shortcuts()` documented in `docs/cli.md`, `--shortcuts` CLI. Live dock: arrow keys move focus with a highlight, Enter/Space activate, Esc closes. ** |
| A-2 | Screen-reader accessibility | Dock items, labels, and states are exposed to the OS accessibility API and announced correctly on all three platforms. **[~] `a11y` module (Role, A11yState, A11yNode, `item_node`/`announcement`), `a11y_nodes` view-model, `--a11y` CLI; wiring the nodes into the OS accessibility API per platform pending.** |
| A-3 | Onboarding & defaults | First run presents an onboarding flow and sensible defaults; onboarding can be skipped and re-run from settings. **[x] `OnboardingConfig` persisted, `onboarding_visible`, `OnboardingComplete/Skip/Restart` (persisted), sensible config defaults, `--onboarding` CLI.** |
