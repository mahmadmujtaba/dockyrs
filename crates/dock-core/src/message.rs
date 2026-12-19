//! Core messages driving the update loop.

use dock_platform::{AppInfo, WindowEvent, WindowId, WindowInfo};

use crate::config::Config;
use crate::layout::PointerZone;
use crate::preview::Preview;

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
  /// Backend discovered the app list.
  SetApps(Vec<AppInfo>),
  /// Backend reported the window list.
  SetWindows(Vec<WindowInfo>),
  /// A list of workspaces (with names) and the current one.
  SetWorkspaces {
    current: u64,
    all: Vec<dock_platform::WorkspaceInfo>,
  },
  /// Pin an app to the dock.
  PinApp(String),
  /// Unpin an app from the dock.
  UnpinApp(String),
  /// Move a pinned app to a new index (order is preserved, C-2/C-9).
  MovePinned { app: String, to: usize },
  /// Request to launch an app (C-1). Emits `Command::Launch`.
  LaunchApp(String),
  /// The shell reports the outcome of a launch request.
  LaunchFinished {
    app: String,
    ok: bool,
    elapsed_ms: u64,
  },
  /// Request to quit an app. Emits `Command::QuitApp`.
  QuitApp(String),
  /// Request to focus a window. Emits `Command::FocusWindow`.
  FocusWindow(u64),
  /// Request to minimize a window. Emits `Command::MinimizeWindow`.
  MinimizeWindow(u64),
  /// Request to switch workspace. Emits `Command::SwitchWorkspace`.
  SwitchWorkspace(u64),
  /// Click a workspace in the switcher (N-1). Emits `SwitchWorkspace` when the
  /// workspace exists; no-op for an unknown id.
  SelectWorkspace(u64),
  /// Update an app's notification badge (0 clears it).
  SetBadge { app: String, count: u32 },
  /// Clear an app's badge when notifications are read/dismissed (S-3).
  ClearBadge(String),
  /// System tray items from the backend (S-2).
  SetTray(Vec<dock_platform::TrayItem>),
  /// A tray item was clicked: activate its owning app (S-2).
  TrayActivated(String),
  /// Live widget data from the host (S-4).
  SetWidgets(Vec<dock_plugins::Widget>),
  /// Finish the onboarding flow (A-3).
  OnboardingComplete,
  /// Skip the onboarding flow (A-3).
  OnboardingSkip,
  /// Re-run onboarding from settings (A-3).
  OnboardingRestart,
  /// Configuration reloaded from disk.
  ApplyConfig(Config),
  /// Update the appearance (theme/icon pack/sizes) live and persist it (U-1/U-2).
  SetAppearance(crate::config::AppearanceConfig),
  /// An OS window event.
  WindowEvent(WindowEvent),
  /// Set auto-hide mode directly (C-4) and persist it.
  SetAutoHide(bool),
  /// Pointer zone changed; advance the auto-hide state machine by `delta_ms`.
  PointerMoved { zone: PointerZone, delta_ms: u64 },
  /// The user started/stopped hovering an app (C-6).
  HoverApp(Option<String>),
  /// Time advanced while hovering, to reveal previews within the budget.
  HoverAdvanced(u64),
  /// Previews were produced for an app (C-6).
  SetPreviews { app: String, previews: Vec<Preview> },
  /// Clicking a preview focuses that window.
  PreviewFocus(WindowId),
  /// Pressing a preview's minimize control minimizes that window.
  PreviewMinimize(WindowId),
  /// Expose all windows of an app (C-7); empty string clears it.
  ExposeWindows(String),
  /// Clicking an app in the dock (N-2): focus its single window, or open its
  /// window list when it has multiple windows.
  ActivateApp(String),
  /// Pick a window from the exposed list: focus it and clear the exposure.
  WindowActivated(WindowId),
  /// Minimize a window from the exposed list.
  WindowMinimized(WindowId),
  /// Begin dragging an item from `from`; `pinned` is its current pin state (C-9).
  DragStart {
    app: String,
    from: usize,
    pinned: bool,
  },
  /// Pointer moved over dock slot `index` with `pinned_count` pinned items.
  DragHover { index: usize, pinned_count: usize },
  /// Pointer left the dock (no drop target).
  DragHoverNone,
  /// Cancel the current drag.
  DragCancel,
  /// Finish the drag, applying the drop target if any.
  DragDrop,
  /// Open the app switcher listing dock-managed windows (N-3).
  SwitcherOpen,
  /// Cycle the switcher highlight forward.
  SwitcherNext,
  /// Cycle the switcher highlight backward.
  SwitcherPrev,
  /// Confirm the highlighted window: focus it and close the switcher.
  SwitcherConfirm,
  /// Close the switcher without focusing.
  SwitcherCancel,
}
