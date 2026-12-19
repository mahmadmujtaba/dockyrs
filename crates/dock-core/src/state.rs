//! Application state and the update loop (feature C-1..C-9, N-1..N-4).

use dock_platform::{AppInfo, WindowEvent, WindowId, WindowInfo};
use std::collections::HashMap;

use crate::command::Command;
use crate::config::Config;
use crate::message::Message;

/// The outcome of the most recent launch request (C-1: must be < 500ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchResult {
  pub app: String,
  pub ok: bool,
  pub elapsed_ms: u64,
}

/// A single item in the dock.
#[derive(Debug, Clone)]
pub struct DockItem {
  pub app: AppInfo,
  pub pinned: bool,
  pub running: bool,
  pub window_count: usize,
}

/// Central application state.
pub struct AppState {
  pub config: Config,
  pub apps: Vec<AppInfo>,
  pub windows: Vec<WindowInfo>,
  pub pinned: Vec<String>,
  pub focused_window: Option<WindowId>,
  pub workspaces: Vec<u64>,
  pub current_workspace: u64,
  /// Badge counts by app id.
  pub badges: HashMap<String, u32>,
  /// Apps currently being launched (launch in flight).
  pub launching: Vec<String>,
  /// Result of the most recent launch, if any.
  pub last_launch: Option<LaunchResult>,
}

impl AppState {
  pub fn new(config: Config) -> Self {
    let pinned = config.dock.pinned_apps.clone();
    Self {
      config,
      apps: Vec::new(),
      windows: Vec::new(),
      pinned,
      focused_window: None,
      workspaces: Vec::new(),
      current_workspace: 0,
      badges: HashMap::new(),
      launching: Vec::new(),
      last_launch: None,
    }
  }

  /// Build the ordered dock items: pinned apps first (in pinned order), then
  /// running apps that are not pinned.
  pub fn dock_items(&self) -> Vec<DockItem> {
    let mut items: Vec<DockItem> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for pinned_id in &self.pinned {
      if let Some(app) = self.apps.iter().find(|a| &a.id == pinned_id) {
        let window_count = self.windows.iter().filter(|w| w.app == app.id).count();
        items.push(DockItem {
          app: app.clone(),
          pinned: true,
          running: window_count > 0,
          window_count,
        });
        seen.push(app.id.clone());
      }
    }

    for app in &self.apps {
      if seen.contains(&app.id) {
        continue;
      }
      let window_count = self.windows.iter().filter(|w| w.app == app.id).count();
      if window_count > 0 {
        items.push(DockItem {
          app: app.clone(),
          pinned: false,
          running: true,
          window_count,
        });
      }
    }

    items
  }

  /// Mirror the pinned list into the config and emit a save command (C-2).
  fn sync_pinned_config(&mut self, commands: &mut Vec<Command>) {
    self.config.dock.pinned_apps = self.pinned.clone();
    commands.push(Command::SaveConfig(Box::new(self.config.clone())));
  }

  /// Handle a message, mutating state and returning the platform commands to
  /// execute as a result (modeled after iced's update loop).
  pub fn update(&mut self, msg: Message) -> Vec<Command> {
    let mut commands = Vec::new();
    match msg {
      Message::SetApps(apps) => self.apps = apps,
      Message::SetWindows(windows) => self.windows = windows,
      Message::PinApp(id) => {
        if !self.pinned.contains(&id) {
          self.pinned.push(id);
          self.sync_pinned_config(&mut commands);
        }
      }
      Message::UnpinApp(id) => {
        let before = self.pinned.len();
        self.pinned.retain(|p| p != &id);
        if self.pinned.len() != before {
          self.sync_pinned_config(&mut commands);
        }
      }
      Message::MovePinned { app, to } => {
        if let Some(from) = self.pinned.iter().position(|p| p == &app) {
          let item = self.pinned.remove(from);
          let idx = to.min(self.pinned.len());
          self.pinned.insert(idx, item);
          if from != idx {
            self.sync_pinned_config(&mut commands);
          }
        }
      }
      Message::LaunchApp(id) => {
        if !self.launching.contains(&id) {
          self.launching.push(id.clone());
        }
        commands.push(Command::Launch(id));
      }
      Message::LaunchFinished {
        app,
        ok,
        elapsed_ms,
      } => {
        self.launching.retain(|a| a != &app);
        self.last_launch = Some(LaunchResult {
          app,
          ok,
          elapsed_ms,
        });
      }
      Message::QuitApp(id) => commands.push(Command::QuitApp(id)),
      Message::FocusWindow(id) => commands.push(Command::FocusWindow(id)),
      Message::MinimizeWindow(id) => commands.push(Command::MinimizeWindow(id)),
      Message::SwitchWorkspace(id) => commands.push(Command::SwitchWorkspace(id)),
      Message::SetWorkspaces { current, all } => {
        self.current_workspace = current;
        self.workspaces = all;
      }
      Message::SetBadge { app, count } => {
        if count == 0 {
          self.badges.remove(&app);
        } else {
          self.badges.insert(app, count);
        }
      }
      Message::ApplyConfig(config) => {
        self.pinned = config.dock.pinned_apps.clone();
        self.config = config;
      }
      Message::WindowEvent(event) => self.apply_window_event(event),
    }
    commands
  }

  fn apply_window_event(&mut self, event: WindowEvent) {
    match event {
      WindowEvent::WindowOpened(w) => self.windows.push(w),
      WindowEvent::WindowClosed(id) => self.windows.retain(|w| w.id != id),
      WindowEvent::WindowFocused(id) => {
        self.focused_window = Some(id);
        for w in &mut self.windows {
          w.focused = w.id == id;
        }
      }
      WindowEvent::WorkspaceChanged(id) => self.current_workspace = id,
      WindowEvent::HotkeyPressed(_) => {
        // Hotkey actions are dispatched by the caller that consumes events.
      }
      WindowEvent::AppLaunched(_) | WindowEvent::AppClosed(_) => {}
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn app(id: &str) -> AppInfo {
    AppInfo {
      id: id.to_string(),
      name: id.to_string(),
      icon: None,
    }
  }

  fn win(id: u64, app_id: &str) -> WindowInfo {
    WindowInfo {
      id,
      app: app_id.to_string(),
      title: format!("win {id}"),
      minimized: false,
      focused: false,
    }
  }

  #[test]
  fn pinned_order_from_config_is_preserved() {
    // Simulates a restart: load config with pinned order, rebuild state.
    let mut cfg = Config::default();
    cfg.dock.pinned_apps = vec!["c".into(), "a".into(), "b".into()];
    let mut state = AppState::new(cfg);
    state.update(Message::SetApps(vec![app("a"), app("b"), app("c")]));

    let order: Vec<String> = state.dock_items().into_iter().map(|i| i.app.id).collect();
    assert_eq!(order, vec!["c", "a", "b"]);
  }

  #[test]
  fn pin_unpin_emit_save_and_sync_config() {
    let mut state = AppState::new(Config::default());

    let cmds = state.update(Message::PinApp("a".into()));
    assert!(matches!(&cmds[0], Command::SaveConfig(cfg) if cfg.dock.pinned_apps == vec!["a"]));
    assert_eq!(state.config.dock.pinned_apps, vec!["a"]);

    // Pinning an already-pinned app emits no save.
    assert!(state.update(Message::PinApp("a".into())).is_empty());

    // Pinning a second app keeps order.
    state.update(Message::PinApp("b".into()));
    assert_eq!(state.pinned, vec!["a", "b"]);

    // Unpin emits a save and updates config.
    let cmds = state.update(Message::UnpinApp("a".into()));
    assert!(matches!(&cmds[0], Command::SaveConfig(cfg) if cfg.dock.pinned_apps == vec!["b"]));
    assert_eq!(state.pinned, vec!["b"]);

    // Unpinning an absent app emits nothing.
    assert!(state.update(Message::UnpinApp("zzz".into())).is_empty());
  }

  #[test]
  fn move_pinned_reorders_and_persists() {
    let mut state = AppState::new(Config::default());
    state.update(Message::PinApp("a".into()));
    state.update(Message::PinApp("b".into()));
    state.update(Message::PinApp("c".into()));

    let cmds = state.update(Message::MovePinned {
      app: "c".into(),
      to: 0,
    });
    assert_eq!(state.pinned, vec!["c", "a", "b"]);
    assert!(
      matches!(&cmds[0], Command::SaveConfig(cfg) if cfg.dock.pinned_apps == vec!["c", "a", "b"])
    );

    // Moving beyond the end clamps to the last position.
    state.update(Message::MovePinned {
      app: "c".into(),
      to: 99,
    });
    assert_eq!(state.pinned, vec!["a", "b", "c"]);

    // Moving an absent app does nothing.
    assert!(state
      .update(Message::MovePinned {
        app: "nope".into(),
        to: 0,
      })
      .is_empty());
  }

  #[test]
  fn launch_emits_command_and_tracks_result() {
    let mut state = AppState::new(Config::default());
    let cmds = state.update(Message::LaunchApp("terminal".into()));
    assert_eq!(cmds, vec![Command::Launch("terminal".into())]);
    assert!(state.launching.contains(&"terminal".to_string()));

    // Launching the same app twice while in flight doesn't duplicate the marker.
    state.update(Message::LaunchApp("terminal".into()));
    assert_eq!(state.launching.len(), 1);

    state.update(Message::LaunchFinished {
      app: "terminal".into(),
      ok: true,
      elapsed_ms: 120,
    });
    assert!(state.launching.is_empty());
    let last = state.last_launch.as_ref().unwrap();
    assert!(last.ok);
    assert_eq!(last.elapsed_ms, 120);
  }

  #[test]
  fn window_and_workspace_messages_emit_commands() {
    let mut state = AppState::new(Config::default());
    assert_eq!(
      state.update(Message::FocusWindow(7)),
      vec![Command::FocusWindow(7)]
    );
    assert_eq!(
      state.update(Message::MinimizeWindow(7)),
      vec![Command::MinimizeWindow(7)]
    );
    assert_eq!(
      state.update(Message::SwitchWorkspace(2)),
      vec![Command::SwitchWorkspace(2)]
    );
    assert_eq!(
      state.update(Message::QuitApp("x".into())),
      vec![Command::QuitApp("x".into())]
    );
  }

  #[test]
  fn pinned_first_then_running() {
    let mut cfg = Config::default();
    cfg.dock.pinned_apps = vec!["pinned".into()];
    let mut state = AppState::new(cfg);
    state.update(Message::SetApps(vec![
      app("pinned"),
      app("running"),
      app("idle"),
    ]));
    state.update(Message::SetWindows(vec![
      win(1, "running"),
      win(2, "running"),
    ]));

    let items = state.dock_items();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].app.id, "pinned");
    assert!(items[0].pinned);
    assert!(!items[0].running);
    assert_eq!(items[1].app.id, "running");
    assert!(items[1].running);
    assert_eq!(items[1].window_count, 2);
  }

  #[test]
  fn pin_and_unpin() {
    let mut state = AppState::new(Config::default());
    state.update(Message::PinApp("a".into()));
    state.update(Message::PinApp("a".into()));
    assert_eq!(state.pinned, vec!["a"]);
    state.update(Message::UnpinApp("a".into()));
    assert!(state.pinned.is_empty());
  }

  #[test]
  fn window_events_update_state() {
    let mut state = AppState::new(Config::default());
    state.update(Message::WindowEvent(WindowEvent::WindowOpened(win(1, "a"))));
    state.update(Message::WindowEvent(WindowEvent::WindowFocused(1)));
    assert_eq!(state.windows.len(), 1);
    assert_eq!(state.focused_window, Some(1));
    assert!(state.windows[0].focused);
    state.update(Message::WindowEvent(WindowEvent::WindowClosed(1)));
    assert!(state.windows.is_empty());
  }
}
