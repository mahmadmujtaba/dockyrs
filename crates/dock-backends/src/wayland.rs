//! Linux/Wayland backend (P-1).
//!
//! Wayland sessions differ widely: wlroots compositors expose
//! `wlr-foreign-toplevel-management`, GNOME/KDE expose portals, and Cinnamon
//! falls back to XWayland. This backend:
//!
//! - discovers applications from freedesktop `.desktop` entries (works on every
//!   Wayland session);
//! - probes the session for window-control capabilities;
//! - uses `wlr-foreign-toplevel-management` for window enumeration/focus/minimize
//!   when the compositor provides it, and otherwise reports those capabilities
//!   as unsupported (requirement P-5) rather than pretending;
//! - launches apps from their `.desktop` `Exec` line.

use crate::desktop::DesktopIndex;
use dock_platform::*;

/// Wayland platform backend.
pub struct WaylandBackend {
  index: DesktopIndex,
  events: EventChannel,
  /// Foreign-toplevel client handle; `None` when the compositor does not
  /// expose `zwlr_foreign_toplevel_manager_v1` (e.g. GNOME, KDE, Cinnamon).
  toplevels: Option<crate::wayland_toplevel::ToplevelHandle>,
  /// EWMH fallback over XWayland, used when `toplevels` is unavailable.
  x11_fallback: Option<crate::ewmh::Ewmh>,
  /// StatusNotifier tray over D-Bus, when a watcher exists.
  tray: Option<crate::tray::Tray>,
  /// xdg-desktop-portal GlobalShortcuts client, when the portal exposes it.
  portal_hotkeys: Option<crate::wayland_hotkeys::PortalHotkeys>,
}

impl WaylandBackend {
  pub fn new() -> PlatformResult<Self> {
    let index = DesktopIndex::load();
    let events = EventChannel::new();
    let toplevels = crate::wayland_toplevel::spawn(events.sender());
    // Only probe XWayland when the native protocol is missing.
    let x11_fallback = if toplevels.is_none() {
      crate::ewmh::Ewmh::connect()
    } else {
      None
    };
    let tray = crate::tray::Tray::connect();
    let portal_hotkeys = crate::wayland_hotkeys::PortalHotkeys::probe();
    Ok(Self {
      index,
      events,
      toplevels,
      x11_fallback,
      tray,
      portal_hotkeys,
    })
  }

  /// Number of discovered desktop applications.
  pub fn app_count(&self) -> usize {
    self.index.apps().len()
  }
}

impl Platform for WaylandBackend {
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
    Ok(self.index.apps())
  }

  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
    if let Some(handle) = &self.toplevels {
      let windows = handle
        .toplevels()
        .into_iter()
        .map(|t| WindowInfo {
          id: t.id,
          app: t.app_id,
          title: t.title,
          minimized: t.minimized,
          focused: t.activated,
        })
        .collect();
      return Ok(self.index.normalize_windows(windows));
    }
    if let Some(fallback) = &self.x11_fallback {
      return Ok(self.index.normalize_windows(fallback.windows()));
    }
    Err(PlatformError::Unsupported(
      "window listing needs wlr-foreign-toplevel-management or EWMH over XWayland".to_string(),
    ))
  }

  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    if let Some(fallback) = &self.x11_fallback {
      return Ok(fallback.workspaces());
    }
    // The wlroots foreign-toplevel protocol does not expose workspaces; they
    // need a compositor-specific channel (e.g. Sway/Hyprland IPC).
    Err(PlatformError::Unsupported(
      "workspaces are not exposed over the wlroots foreign-toplevel protocol".to_string(),
    ))
  }

  fn switch_workspace(&self, id: WorkspaceId) -> PlatformResult<()> {
    if let Some(fallback) = &self.x11_fallback {
      return fallback.switch_desktop(id);
    }
    Err(PlatformError::Unsupported(
      "workspace switching is not supported on this session".to_string(),
    ))
  }

  fn focus_window(&self, id: WindowId) -> PlatformResult<()> {
    if let Some(handle) = &self.toplevels {
      handle.activate(id);
      return Ok(());
    }
    if let Some(fallback) = &self.x11_fallback {
      return fallback.focus(id);
    }
    Err(PlatformError::Unsupported(
      "focus needs wlr-foreign-toplevel-management or EWMH over XWayland".to_string(),
    ))
  }

  fn minimize_window(&self, id: WindowId) -> PlatformResult<()> {
    if let Some(handle) = &self.toplevels {
      handle.set_minimized(id, true);
      return Ok(());
    }
    if let Some(fallback) = &self.x11_fallback {
      return fallback.minimize(id);
    }
    Err(PlatformError::Unsupported(
      "minimize needs wlr-foreign-toplevel-management or EWMH over XWayland".to_string(),
    ))
  }

  fn launch(&self, app: &AppId) -> PlatformResult<()> {
    self.index.launch(app).map_err(PlatformError::Backend)
  }

  fn quit_app(&self, app: &AppId) -> PlatformResult<()> {
    if let Some(handle) = &self.toplevels {
      let windows: Vec<WindowId> = handle
        .toplevels()
        .into_iter()
        .filter(|t| &t.app_id == app)
        .map(|t| t.id)
        .collect();
      if windows.is_empty() {
        return Err(PlatformError::Backend(format!("no windows for app: {app}")));
      }
      for id in windows {
        handle.close(id);
      }
      return Ok(());
    }
    if let Some(fallback) = &self.x11_fallback {
      let windows: Vec<WindowId> = fallback
        .windows()
        .into_iter()
        .filter(|w| &w.app == app)
        .map(|w| w.id)
        .collect();
      if windows.is_empty() {
        return Err(PlatformError::Backend(format!("no windows for app: {app}")));
      }
      for id in windows {
        fallback.close(id)?;
      }
      return Ok(());
    }
    Err(PlatformError::Unsupported(
      "quitting apps needs window control".to_string(),
    ))
  }

  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    if let Some(tray) = &self.tray {
      return tray.items();
    }
    Err(PlatformError::Unsupported(
      "system tray needs a StatusNotifierWatcher on the session bus".to_string(),
    ))
  }

  fn thumbnail(
    &self,
    id: WindowId,
    max_width: u32,
    max_height: u32,
  ) -> PlatformResult<Option<Thumbnail>> {
    // Prefer XWayland/X11 capture when available: it captures the exact
    // window via its geometry. Otherwise fall back to native wlr-screencopy
    // (which can only capture the whole output, scaled).
    if let Some(fallback) = &self.x11_fallback {
      if let Some(thumb) = fallback.thumbnail(id, max_width, max_height) {
        return Ok(Some(thumb));
      }
    }
    if self.toplevels.is_some() {
      if let Some(thumb) = crate::wayland_capture::capture_thumbnail(max_width, max_height) {
        return Ok(Some(thumb));
      }
    }
    Err(PlatformError::Unsupported(
      "window capture is not available on this Wayland session".to_string(),
    ))
  }

  fn register_hotkeys(&self, keys: &[Hotkey]) -> PlatformResult<()> {
    if keys.is_empty() {
      return Ok(());
    }
    if let Some(portal) = &self.portal_hotkeys {
      return portal.register(keys, self.events.sender());
    }
    // Other Waylands have no portable global hotkey API: wlroots compositors
    // configure binds in compositor config; the GlobalShortcuts portal is not
    // present on Cinnamon (or older GNOME/KDE).
    Err(PlatformError::Unsupported(
      "global hotkeys need xdg-desktop-portal GlobalShortcuts or compositor config".to_string(),
    ))
  }

  fn capabilities(&self) -> Vec<Capability> {
    let mut caps = vec![Capability::Events];
    if self.toplevels.is_some() || self.x11_fallback.is_some() {
      caps.push(Capability::WindowControl);
    }
    if self.x11_fallback.is_some() {
      caps.push(Capability::Workspaces);
    }
    if self.tray.is_some() {
      caps.push(Capability::Tray);
    }
    if self.portal_hotkeys.is_some() {
      caps.push(Capability::Hotkeys);
    }
    if self.x11_fallback.is_some() {
      caps.push(Capability::Previews);
    }
    caps
  }

  fn poll_events(&self) -> Vec<WindowEvent> {
    self.events.drain()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn backend_builds_in_current_session() {
    // Only meaningful when a Wayland display is available.
    if std::env::var("WAYLAND_DISPLAY").is_err() {
      return;
    }
    let backend = WaylandBackend::new().expect("backend should construct");
    let caps = backend.capabilities();
    assert!(caps.contains(&Capability::Events));
    // A compositor without the wlr protocol must report Unsupported, not panic
    // — unless the EWMH/XWayland fallback is available.
    if !caps.contains(&Capability::WindowControl) {
      let err = backend.list_windows().unwrap_err();
      assert!(matches!(err, PlatformError::Unsupported(_)));
    } else {
      // Listing must not error when window control is advertised.
      assert!(backend.list_windows().is_ok());
    }
    // Workspaces come from the EWMH fallback when it is connected.
    if caps.contains(&Capability::Workspaces) {
      let ws = backend.workspaces().expect("workspaces should load");
      assert!(!ws.all.is_empty());
      assert!(ws.current < ws.all.len() as u64);
    }
    // Tray items come from the StatusNotifier watcher when present.
    if caps.contains(&Capability::Tray) {
      assert!(backend.tray_items().is_ok());
    } else {
      assert!(matches!(
        backend.tray_items().unwrap_err(),
        PlatformError::Unsupported(_)
      ));
    }
    // Hotkeys need the GlobalShortcuts portal; without it, Unsupported.
    if !caps.contains(&Capability::Hotkeys) {
      let hk = vec![Hotkey {
        keys: "Ctrl+Alt+F12".to_string(),
        action: "test".to_string(),
      }];
      assert!(matches!(
        backend.register_hotkeys(&hk).unwrap_err(),
        PlatformError::Unsupported(_)
      ));
    }
  }
}
