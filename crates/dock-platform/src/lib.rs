//! Shared platform types and the `Platform` trait that every OS backend implements.

use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvent {
  AppLaunched(AppInfo),
  AppClosed(AppId),
  WindowOpened(WindowInfo),
  WindowClosed(WindowId),
  WindowFocused(WindowId),
  /// A window was minimized or restored (N-4).
  WindowMinimized {
    id: WindowId,
    minimized: bool,
  },
  WorkspaceChanged(WorkspaceId),
  /// The set of workspaces changed (added/removed/renamed) (N-1).
  WorkspaceListChanged(Vec<WorkspaceInfo>),
  /// A registered global hotkey was pressed; carries the action name.
  HotkeyPressed(String),
}

/// A capability the backend can provide on the current session.
///
/// Wayland sessions vary widely (wlroots compositors, GNOME/KDE portals,
/// Cinnamon/XWayland...). Backends probe what is available and report it here;
/// the core and UI degrade gracefully using `Platform::capabilities`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
  /// Window enumeration, focus and minimize.
  WindowControl,
  /// Virtual desktops / workspaces.
  Workspaces,
  /// System tray items.
  Tray,
  /// Global hotkeys.
  Hotkeys,
  /// Live window/app events.
  Events,
  /// Window thumbnails for previews (C-6).
  Previews,
}

/// Thread-safe event queue a backend pushes `WindowEvent`s into and the core
/// drains from.
#[derive(Clone)]
pub struct EventChannel {
  tx: Sender<WindowEvent>,
  rx: std::sync::Arc<Mutex<Receiver<WindowEvent>>>,
}

impl EventChannel {
  pub fn new() -> Self {
    let (tx, rx) = mpsc::channel();
    Self {
      tx,
      rx: std::sync::Arc::new(Mutex::new(rx)),
    }
  }

  /// Sender handle, cheap to clone into backend threads/tasks.
  pub fn sender(&self) -> EventSender {
    EventSender {
      tx: self.tx.clone(),
    }
  }

  /// Drain all currently queued events.
  pub fn drain(&self) -> Vec<WindowEvent> {
    let rx = self.rx.lock().expect("event channel mutex poisoned");
    rx.try_iter().collect()
  }
}

impl Default for EventChannel {
  fn default() -> Self {
    Self::new()
  }
}

/// Clonable sender for pushing events from backend callbacks/threads.
#[derive(Clone)]
pub struct EventSender {
  tx: Sender<WindowEvent>,
}

impl EventSender {
  pub fn send(&self, event: WindowEvent) {
    // A dropped receiver is harmless: the core stopped listening.
    let _ = self.tx.send(event);
  }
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

  // Workspace actions
  fn switch_workspace(&self, id: WorkspaceId) -> PlatformResult<()> {
    let _ = id;
    Err(PlatformError::Unsupported(
      "workspace switching is not supported on this session".to_string(),
    ))
  }

  // App actions
  fn launch(&self, app: &AppId) -> PlatformResult<()>;
  fn quit_app(&self, app: &AppId) -> PlatformResult<()>;

  // Tray / badges
  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>>;

  // Hotkeys
  fn register_hotkeys(&self, keys: &[Hotkey]) -> PlatformResult<()>;

  /// Capabilities available on the current session.
  fn capabilities(&self) -> Vec<Capability> {
    Vec::new()
  }

  /// Drain queued `WindowEvent`s produced by the backend.
  fn poll_events(&self) -> Vec<WindowEvent> {
    Vec::new()
  }

  /// Capture a thumbnail of a window for previews (C-6).
  ///
  /// Returns raw RGBA pixels (8 bits per channel, row-major, top-left origin)
  /// sized `max_width` x `max_height` (preserving aspect where possible).
  /// Returns `Ok(None)` when the window cannot be captured (e.g. minimized or
  /// obscured), or `Unsupported` when the session cannot capture windows.
  fn thumbnail(
    &self,
    _id: WindowId,
    _max_width: u32,
    _max_height: u32,
  ) -> PlatformResult<Option<Thumbnail>> {
    Err(PlatformError::Unsupported(
      "window capture is not supported on this session".to_string(),
    ))
  }
}

/// A captured window thumbnail as raw RGBA pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
  pub width: u32,
  pub height: u32,
  /// `width * height * 4` bytes, RGBA, top-left origin.
  pub rgba: Vec<u8>,
}

impl Thumbnail {
  /// Convert a BGRX buffer (as returned by X11 ZPixmap on little-endian) into
  /// RGBA, optionally at a scaled size.
  pub fn from_bgrx(width: u32, height: u32, bgrx: &[u8]) -> Self {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for chunk in bgrx
      .as_chunks::<4>()
      .0
      .iter()
      .take((width * height) as usize)
    {
      // X11 ZPixmap on little-endian is B, G, R, X (pad).
      rgba.push(chunk[2]);
      rgba.push(chunk[1]);
      rgba.push(chunk[0]);
      rgba.push(255);
    }
    Self {
      width,
      height,
      rgba,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn event_channel_drains_queued_events() {
    let channel = EventChannel::new();
    let sender = channel.sender();
    sender.send(WindowEvent::WindowFocused(1));
    sender.send(WindowEvent::WindowClosed(2));

    let drained = channel.drain();
    assert_eq!(drained.len(), 2);
    assert!(channel.drain().is_empty());
  }

  #[test]
  fn event_channel_sender_is_send() {
    fn assert_send<T: Send + Sync>() {}
    assert_send::<EventSender>();
    assert_send::<EventChannel>();
  }
}
