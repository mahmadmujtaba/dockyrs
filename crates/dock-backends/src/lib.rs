//! Per-OS `Platform` backends, feature-gated.
//!
//! Native backends are added incrementally (Wayland first, then X11, macOS,
//! Windows). Until a native backend exists, `MockBackend` provides a working
//! `Platform` implementation so core and UI can be developed and tested.

use dock_platform::*;

pub mod mock;

// Shared Linux modules, available under either Linux backend feature.
#[cfg(any(feature = "linux-wayland", feature = "linux-x11"))]
pub mod desktop;

#[cfg(any(feature = "linux-wayland", feature = "linux-x11"))]
pub mod ewmh;

#[cfg(any(feature = "linux-wayland", feature = "linux-x11"))]
pub mod tray;

#[cfg(feature = "linux-wayland")]
pub mod wayland;

#[cfg(feature = "linux-x11")]
pub mod x11;

#[cfg(feature = "linux-x11")]
pub mod x11_hotkeys;

#[cfg(feature = "linux-wayland")]
pub mod wayland_toplevel;

#[cfg(feature = "linux-wayland")]
pub mod wayland_hotkeys;

/// Select the backend for the current OS and enabled features.
///
/// Returns an error when the current OS has no enabled backend, so the binary
/// fails fast rather than silently doing nothing (requirement P-5).
pub fn current() -> PlatformResult<Box<dyn Platform>> {
  let backend = select()?;
  Ok(backend)
}

#[cfg(all(target_os = "linux", feature = "linux-wayland"))]
fn select() -> PlatformResult<Box<dyn Platform>> {
  Ok(Box::new(wayland::WaylandBackend::new()?))
}

#[cfg(all(
  target_os = "linux",
  not(feature = "linux-wayland"),
  feature = "linux-x11"
))]
fn select() -> PlatformResult<Box<dyn Platform>> {
  Ok(Box::new(x11::X11Backend::new()?))
}

#[cfg(all(target_os = "macos", feature = "macos"))]
fn select() -> PlatformResult<Box<dyn Platform>> {
  Ok(Box::new(macos::MacosBackend::new()?))
}

#[cfg(all(target_os = "windows", feature = "windows"))]
fn select() -> PlatformResult<Box<dyn Platform>> {
  Ok(Box::new(windows::WindowsBackend::new()?))
}

#[cfg(not(any(
  all(
    target_os = "linux",
    any(feature = "linux-wayland", feature = "linux-x11")
  ),
  all(target_os = "macos", feature = "macos"),
  all(target_os = "windows", feature = "windows")
)))]
fn select() -> PlatformResult<Box<dyn Platform>> {
  Err(PlatformError::Unsupported(
    "no backend feature enabled for this OS".to_string(),
  ))
}

/// Generate a backend that currently forwards to the mock implementation.
///
/// One of these is replaced by a real implementation per platform as work
/// progresses; the rest keep the workspace compiling.
#[cfg(any(feature = "macos", feature = "windows"))]
macro_rules! stub_backend {
  ($module:ident, $name:ident) => {
    pub mod $module {
      use dock_platform::*;

      pub struct $name {
        inner: crate::mock::MockBackend,
      }

      impl $name {
        pub fn new() -> PlatformResult<Self> {
          Ok(Self {
            inner: crate::mock::MockBackend::new(),
          })
        }
      }

      impl Platform for $name {
        fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
          self.inner.list_apps()
        }
        fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
          self.inner.list_windows()
        }
        fn workspaces(&self) -> PlatformResult<WorkspaceState> {
          self.inner.workspaces()
        }
        fn focus_window(&self, id: WindowId) -> PlatformResult<()> {
          self.inner.focus_window(id)
        }
        fn minimize_window(&self, id: WindowId) -> PlatformResult<()> {
          self.inner.minimize_window(id)
        }
        fn launch(&self, app: &AppId) -> PlatformResult<()> {
          self.inner.launch(app)
        }
        fn quit_app(&self, app: &AppId) -> PlatformResult<()> {
          self.inner.quit_app(app)
        }
        fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
          self.inner.tray_items()
        }
        fn register_hotkeys(&self, keys: &[Hotkey]) -> PlatformResult<()> {
          self.inner.register_hotkeys(keys)
        }
        fn capabilities(&self) -> Vec<Capability> {
          self.inner.capabilities()
        }
        fn poll_events(&self) -> Vec<WindowEvent> {
          self.inner.poll_events()
        }
      }
    }
  };
}

#[cfg(feature = "macos")]
stub_backend!(macos, MacosBackend);
#[cfg(feature = "windows")]
stub_backend!(windows, WindowsBackend);
