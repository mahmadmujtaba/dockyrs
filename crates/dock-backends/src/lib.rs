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

#[cfg(feature = "linux-wayland")]
pub mod wayland_capture;

#[cfg(feature = "macos")]
pub mod macos;

#[cfg(feature = "windows")]
pub mod windows;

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
