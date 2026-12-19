//! Shared platform types and the `Platform` trait that every OS backend implements.

use std::fmt;

/// Opaque identifier for an application.
pub type AppId = String;

/// Opaque identifier for a window.
pub type WindowId = u64;

/// Opaque identifier for a workspace / virtual desktop.
pub type WorkspaceId = u64;

/// Information about an installed application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
  pub id: AppId,
  pub name: String,
  pub icon: Option<String>,
}

/// Information about a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
  pub id: WindowId,
  pub app: AppId,
  pub title: String,
  /// Whether the window is currently minimized.
  pub minimized: bool,
  /// Whether the window currently has focus.
  pub focused: bool,
}

/// Snapshot of workspace state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceState {
  pub current: WorkspaceId,
  pub all: Vec<WorkspaceInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
  pub id: WorkspaceId,
  pub name: String,
}

/// System tray / status area item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
  pub id: String,
  pub title: String,
}

/// A hotkey binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotkey {
  pub keys: String,
  pub action: String,
}

/// Events emitted by a backend as OS state changes.
#[derive(Debug, Clone)]
pub enum WindowEvent {
  AppLaunched(AppInfo),
  AppClosed(AppId),
  WindowOpened(WindowInfo),
  WindowClosed(WindowId),
  WindowFocused(WindowId),
  WorkspaceChanged(WorkspaceId),
}

/// Errors returned by platform operations.
#[derive(Debug)]
pub enum PlatformError {
  Unsupported(String),
  Backend(String),
}

impl fmt::Display for PlatformError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      PlatformError::Unsupported(s) => write!(f, "unsupported: {s}"),
      PlatformError::Backend(s) => write!(f, "backend error: {s}"),
    }
  }
}

impl std::error::Error for PlatformError {}

pub type PlatformResult<T> = Result<T, PlatformError>;

/// The single boundary between the core and an OS backend.
pub trait Platform: Send + Sync {
  // Discovery
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>>;
  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>>;
  fn workspaces(&self) -> PlatformResult<WorkspaceState>;

  // Window actions
  fn focus_window(&self, id: WindowId) -> PlatformResult<()>;
  fn minimize_window(&self, id: WindowId) -> PlatformResult<()>;

  // App actions
  fn launch(&self, app: &AppId) -> PlatformResult<()>;
  fn quit_app(&self, app: &AppId) -> PlatformResult<()>;

  // Tray / badges
  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>>;

  // Hotkeys
  fn register_hotkeys(&self, keys: &[Hotkey]) -> PlatformResult<()>;
}
