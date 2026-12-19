//! Commands the core asks the shell to execute against the platform backend.
//!
//! `AppState::update` is pure — it mutates state and returns the commands that
//! result from a message. The shell (binary/UI) maps each command onto the
//! `Platform` trait, keeping the core platform-agnostic and testable.

use dock_platform::{AppId, WindowId, WorkspaceId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
  /// Launch an application by id (C-1).
  Launch(AppId),
  /// Focus a window.
  FocusWindow(WindowId),
  /// Minimize a window.
  MinimizeWindow(WindowId),
  /// Quit an application (close its windows).
  QuitApp(AppId),
  /// Switch to a workspace.
  SwitchWorkspace(WorkspaceId),
}
