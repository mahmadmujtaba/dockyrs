//! Linux/X11 backend (P-2).
//!
//! Talks EWMH over X11 (`$DISPLAY`) using `x11rb` for window control and
//! workspaces, `.desktop` entries for app discovery/launch, and
//! StatusNotifierItem over D-Bus for the tray.

use crate::desktop::DesktopIndex;
use crate::ewmh::Ewmh;
use crate::tray::Tray;
use dock_platform::*;

/// Linux/X11 platform backend.
pub struct X11Backend {
  index: DesktopIndex,
  ewmh: Ewmh,
  tray: Option<Tray>,
  events: EventChannel,
  hotkeys: std::sync::Mutex<Option<crate::x11_hotkeys::HotkeyManager>>,
}

impl X11Backend {
  pub fn new() -> PlatformResult<Self> {
    let ewmh = Ewmh::connect().ok_or_else(|| {
      PlatformError::Unsupported("no EWMH-capable X11 window manager on this display".to_string())
    })?;
    Ok(Self {
      index: DesktopIndex::load(),
      ewmh,
      tray: Tray::connect(),
      events: EventChannel::new(),
      hotkeys: std::sync::Mutex::new(None),
    })
  }
}

impl Platform for X11Backend {
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
    Ok(self.index.apps())
  }

  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
    Ok(self.index.normalize_windows(self.ewmh.windows()))
  }

  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    Ok(self.ewmh.workspaces())
  }

  fn switch_workspace(&self, id: WorkspaceId) -> PlatformResult<()> {
    self.ewmh.switch_desktop(id)
  }

  fn focus_window(&self, id: WindowId) -> PlatformResult<()> {
    self.ewmh.focus(id)
  }

  fn minimize_window(&self, id: WindowId) -> PlatformResult<()> {
    self.ewmh.minimize(id)
  }

  fn launch(&self, app: &AppId) -> PlatformResult<()> {
    self.index.launch(app).map_err(PlatformError::Backend)
  }

  fn quit_app(&self, app: &AppId) -> PlatformResult<()> {
    let windows: Vec<WindowId> = self
      .ewmh
      .windows()
      .into_iter()
      .filter(|w| &w.app == app)
      .map(|w| w.id)
      .collect();
    if windows.is_empty() {
      return Err(PlatformError::Backend(format!("no windows for app: {app}")));
    }
    for id in windows {
      self.ewmh.close(id)?;
    }
    Ok(())
  }

  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    match &self.tray {
      Some(tray) => tray.items(),
      None => Err(PlatformError::Unsupported(
        "system tray needs a StatusNotifierWatcher on the session bus".to_string(),
      )),
    }
  }

  fn register_hotkeys(&self, keys: &[Hotkey]) -> PlatformResult<()> {
    let mut guard = self.hotkeys.lock().unwrap();
    if let Some(existing) = guard.as_ref() {
      existing.stop();
    }
    if keys.is_empty() {
      *guard = None;
      return Ok(());
    }
    let manager = crate::x11_hotkeys::HotkeyManager::start(keys, self.events.sender())?;
    *guard = Some(manager);
    Ok(())
  }

  fn thumbnail(
    &self,
    id: WindowId,
    max_width: u32,
    max_height: u32,
  ) -> PlatformResult<Option<Thumbnail>> {
    Ok(self.ewmh.thumbnail(id, max_width, max_height))
  }

  fn capabilities(&self) -> Vec<Capability> {
    let mut caps = vec![
      Capability::WindowControl,
      Capability::Workspaces,
      Capability::Events,
      Capability::Hotkeys,
      Capability::Previews,
    ];
    if self.tray.is_some() {
      caps.push(Capability::Tray);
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
  fn backend_builds_when_x11_available() {
    // Only meaningful when an X display with EWMH is reachable.
    if std::env::var("DISPLAY").is_err() {
      return;
    }
    if let Ok(backend) = X11Backend::new() {
      let caps = backend.capabilities();
      assert!(caps.contains(&Capability::WindowControl));
      assert!(caps.contains(&Capability::Hotkeys));
      assert!(backend.list_apps().is_ok());
      assert!(backend.list_windows().is_ok());
      assert!(backend.workspaces().is_ok());
      // Grabbing a key combination should succeed on a real X11 display.
      let hk = vec![Hotkey {
        keys: "Ctrl+Alt+F12".to_string(),
        action: "test-action".to_string(),
      }];
      assert!(backend.register_hotkeys(&hk).is_ok());
    }
  }
}
