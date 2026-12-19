//! Core messages driving the update loop.

use dock_platform::{AppInfo, WindowEvent, WindowInfo};

use crate::config::Config;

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
  /// Update an app's notification badge (0 clears it).
  SetBadge { app: String, count: u32 },
  /// Configuration reloaded from disk.
  ApplyConfig(Config),
  /// An OS window event.
  WindowEvent(WindowEvent),
}
