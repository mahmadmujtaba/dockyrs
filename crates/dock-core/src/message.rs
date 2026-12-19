//! Core messages driving the update loop.

use dock_platform::{AppInfo, WindowEvent, WindowInfo};

use crate::config::Config;
use crate::layout::PointerZone;

#[derive(Debug, Clone)]
pub enum Message {
  /// Backend discovered the app list.
  SetApps(Vec<AppInfo>),
  /// Backend reported the window list.
  SetWindows(Vec<WindowInfo>),
  /// A list of workspaces and the current one.
  SetWorkspaces { current: u64, all: Vec<u64> },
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
  /// Update an app's notification badge (0 clears it).
  SetBadge { app: String, count: u32 },
  /// Configuration reloaded from disk.
  ApplyConfig(Config),
  /// An OS window event.
  WindowEvent(WindowEvent),
  /// Set auto-hide mode directly (C-4) and persist it.
  SetAutoHide(bool),
  /// Pointer zone changed; advance the auto-hide state machine by `delta_ms`.
  PointerMoved { zone: PointerZone, delta_ms: u64 },
}
