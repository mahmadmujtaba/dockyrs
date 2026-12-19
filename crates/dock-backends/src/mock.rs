//! In-memory mock backend used while native backends are under construction.

use dock_platform::*;
use std::sync::Mutex;

#[derive(Default)]
pub struct MockBackend {
  apps: Mutex<Vec<AppInfo>>,
  windows: Mutex<Vec<WindowInfo>>,
  workspaces: Mutex<WorkspaceState>,
  tray: Mutex<Vec<TrayItem>>,
}

impl MockBackend {
  pub fn new() -> Self {
    let me = Self::default();
    *me.apps.lock().unwrap() = vec![
      AppInfo {
        id: "terminal".into(),
        name: "Terminal".into(),
        icon: Some("terminal".into()),
      },
      AppInfo {
        id: "browser".into(),
        name: "Browser".into(),
        icon: Some("browser".into()),
      },
    ];
    *me.workspaces.lock().unwrap() = WorkspaceState {
      current: 1,
      all: vec![
        WorkspaceInfo {
          id: 1,
          name: "1".into(),
        },
        WorkspaceInfo {
          id: 2,
          name: "2".into(),
        },
      ],
    };
    me
  }
}

impl Platform for MockBackend {
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
    Ok(self.apps.lock().unwrap().clone())
  }

  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
    Ok(self.windows.lock().unwrap().clone())
  }

  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    Ok(self.workspaces.lock().unwrap().clone())
  }

  fn focus_window(&self, id: WindowId) -> PlatformResult<()> {
    let mut windows = self.windows.lock().unwrap();
    for w in windows.iter_mut() {
      w.focused = w.id == id;
    }
    Ok(())
  }

  fn minimize_window(&self, id: WindowId) -> PlatformResult<()> {
    let mut windows = self.windows.lock().unwrap();
    if let Some(w) = windows.iter_mut().find(|w| w.id == id) {
      w.minimized = true;
    }
    Ok(())
  }

  fn launch(&self, _app: &AppId) -> PlatformResult<()> {
    Ok(())
  }

  fn quit_app(&self, _app: &AppId) -> PlatformResult<()> {
    Ok(())
  }

  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    Ok(self.tray.lock().unwrap().clone())
  }

  fn register_hotkeys(&self, _keys: &[Hotkey]) -> PlatformResult<()> {
    Ok(())
  }

  fn capabilities(&self) -> Vec<Capability> {
    vec![
      Capability::WindowControl,
      Capability::Workspaces,
      Capability::Tray,
      Capability::Hotkeys,
      Capability::Events,
    ]
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn mock_lists_apps() {
    let backend = MockBackend::new();
    let apps = backend.list_apps().unwrap();
    assert!(apps.len() >= 2);
  }

  #[test]
  fn focus_and_minimize_update_windows() {
    let backend = MockBackend::new();
    *backend.windows.lock().unwrap() = vec![
      WindowInfo {
        id: 1,
        app: "terminal".into(),
        title: "t".into(),
        minimized: false,
        focused: false,
      },
      WindowInfo {
        id: 2,
        app: "browser".into(),
        title: "b".into(),
        minimized: false,
        focused: false,
      },
    ];
    backend.focus_window(2).unwrap();
    assert!(backend.list_windows().unwrap()[1].focused);
    backend.minimize_window(1).unwrap();
    assert!(backend.list_windows().unwrap()[0].minimized);
  }
}
