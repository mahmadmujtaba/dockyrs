//! Application state and the update loop (feature C-1..C-9, N-1..N-4).

use dock_platform::{AppInfo, TrayItem, WindowEvent, WindowId, WindowInfo, WorkspaceInfo};
use std::collections::HashMap;

use crate::animation::MinimizeAnim;
use crate::command::Command;
use crate::config::Config;
use crate::drag::DragState;
use crate::layout::AutoHide;
use crate::message::Message;
use crate::preview::{HoverState, Preview};
use crate::switcher::{Switcher, SwitcherEntry};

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
  pub workspaces: Vec<WorkspaceInfo>,
  pub current_workspace: u64,
  /// Badge counts by app id.
  pub badges: HashMap<String, u32>,
  /// Apps currently being launched (launch in flight).
  pub launching: Vec<String>,
  /// Result of the most recent launch, if any.
  pub last_launch: Option<LaunchResult>,
  /// Auto-hide visibility state machine (C-4).
  pub auto_hide: AutoHide,
  /// Hover state for window previews (C-6).
  pub hover: HoverState,
  /// Window previews by app id (C-6).
  pub previews: HashMap<String, Vec<Preview>>,
  /// The app whose window list is currently exposed (C-7).
  pub exposed_app: Option<String>,
  /// Drag-and-drop state (C-9).
  pub drag: DragState,
  /// App-switcher state (N-3).
  pub switcher: Switcher,
  /// Minimize/unminimize animation (N-4).
  pub minimize_anim: MinimizeAnim,
  /// System tray items (S-2).
  pub tray: Vec<TrayItem>,
  /// Live built-in widget data (S-4).
  pub widgets: Vec<dock_plugins::Widget>,
}

impl AppState {
  pub fn new(config: Config) -> Self {
    let pinned = config.dock.pinned_apps.clone();
    let auto_hide = AutoHide::new(config.dock.auto_hide);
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
      auto_hide,
      hover: HoverState::default(),
      previews: HashMap::new(),
      exposed_app: None,
      drag: DragState::new(),
      switcher: Switcher::new(),
      minimize_anim: MinimizeAnim::new(200.0),
      tray: Vec::new(),
      widgets: Vec::new(),
    }
  }

  /// Build the ordered dock items: pinned apps first (in pinned order), then
  /// running apps (C-3) that are not pinned.
  ///
  /// A running app appears automatically even when it has no matching catalog
  /// entry (its `AppInfo` is synthesized from the window's app id).
  pub fn dock_items(&self) -> Vec<DockItem> {
    let mut items: Vec<DockItem> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for pinned_id in &self.pinned {
      let app = self
        .apps
        .iter()
        .find(|a| &a.id == pinned_id)
        .cloned()
        .unwrap_or_else(|| AppInfo {
          id: pinned_id.clone(),
          name: pinned_id.clone(),
          icon: None,
        });
      let window_count = self.windows.iter().filter(|w| w.app == app.id).count();
      items.push(DockItem {
        app: app.clone(),
        pinned: true,
        running: window_count > 0,
        window_count,
      });
      seen.push(app.id);
    }

    // Running apps: known catalog entries first (in catalog order), then any
    // window app ids that have no catalog entry.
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
        seen.push(app.id.clone());
      }
    }
    for window in &self.windows {
      if window.app.is_empty() || seen.contains(&window.app) {
        continue;
      }
      let window_count = self.windows.iter().filter(|w| w.app == window.app).count();
      items.push(DockItem {
        app: AppInfo {
          id: window.app.clone(),
          name: window.app.clone(),
          icon: None,
        },
        pinned: false,
        running: true,
        window_count,
      });
      seen.push(window.app.clone());
    }

    items
  }

  /// All windows belonging to an app (C-7 grouping).
  pub fn windows_for(&self, app: &str) -> Vec<&WindowInfo> {
    self.windows.iter().filter(|w| w.app == app).collect()
  }

  /// Whether the onboarding flow should be shown (first run, A-3).
  pub fn onboarding_visible(&self) -> bool {
    !self.config.onboarding.completed
  }

  /// Unread notification badge count for an app (S-3), 0 if none.
  pub fn badge_for(&self, app: &str) -> u32 {
    self.badges.get(app).copied().unwrap_or(0)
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
      Message::SetWindows(windows) => {
        // Thumbnails go stale when the window set changes (C-6).
        self.previews.clear();
        self.windows = windows;
      }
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
      // N-1: clicking a workspace switches to it.
      Message::SelectWorkspace(id) => {
        if self.workspaces.iter().any(|w| w.id == id) {
          commands.push(Command::SwitchWorkspace(id));
        }
      }
      Message::SetBadge { app, count } => {
        if count == 0 {
          self.badges.remove(&app);
        } else {
          self.badges.insert(app, count);
        }
      }
      // A-3: onboarding — completing/skipping persists; restarting re-arms it.
      Message::OnboardingComplete => {
        self.config.onboarding.completed = true;
        commands.push(Command::SaveConfig(Box::new(self.config.clone())));
      }
      Message::OnboardingSkip => {
        self.config.onboarding.completed = true;
        self.config.onboarding.skipped = true;
        commands.push(Command::SaveConfig(Box::new(self.config.clone())));
      }
      Message::OnboardingRestart => {
        self.config.onboarding.completed = false;
        self.config.onboarding.skipped = false;
        commands.push(Command::SaveConfig(Box::new(self.config.clone())));
      }
      // S-2: tray items from the backend.
      Message::SetTray(items) => self.tray = items,
      // S-4: live widget data.
      Message::SetWidgets(widgets) => self.widgets = widgets,
      // S-2: clicking a tray item activates its owning app (focus its first
      // window if one can be matched by title/id).
      Message::TrayActivated(id) => {
        let key = id.to_lowercase();
        if let Some(app) = self.apps.iter().find(|a| {
          let al = a.name.to_lowercase();
          let il = a.id.to_lowercase();
          !key.is_empty()
            && (key.contains(&il) || il.contains(&key) || al == key || key.contains(&al))
        }) {
          if let Some(w) = self.windows.iter().find(|w| w.app == app.id) {
            commands.push(Command::FocusWindow(w.id));
          } else {
            commands.push(Command::Launch(app.id.clone()));
          }
        }
      }
      // S-3: badge clears when notifications are read/dismissed.
      Message::ClearBadge(app) => {
        self.badges.remove(&app);
      }
      Message::ApplyConfig(config) => {
        self.pinned = config.dock.pinned_apps.clone();
        self.auto_hide.set_enabled(config.dock.auto_hide);
        self.config = config;
      }
      Message::SetAppearance(appearance) => {
        self.config.appearance = appearance;
        commands.push(Command::SaveConfig(Box::new(self.config.clone())));
      }
      Message::SetAutoHide(enabled) => {
        self.config.dock.auto_hide = enabled;
        self.auto_hide.set_enabled(enabled);
        commands.push(Command::SaveConfig(Box::new(self.config.clone())));
      }
      Message::PointerMoved { zone, delta_ms } => {
        self.auto_hide.advance(zone, delta_ms);
      }
      Message::HoverApp(app) => {
        self.hover.hover(app);
      }
      Message::HoverAdvanced(delta_ms) => {
        self.hover.advance(delta_ms);
      }
      Message::SetPreviews { app, previews } => {
        self.previews.insert(app, previews);
      }
      Message::PreviewFocus(window) => commands.push(Command::FocusWindow(window)),
      Message::PreviewMinimize(window) => commands.push(Command::MinimizeWindow(window)),
      // C-7: expose all windows of an app, and act on an individual window.
      Message::ExposeWindows(app) => {
        self.exposed_app = if app.is_empty() { None } else { Some(app) };
      }
      // N-2: clicking an app in the dock. One window -> focus it directly;
      // multiple windows -> open its window list.
      Message::ActivateApp(app) => {
        let ids: Vec<WindowId> = self.windows_for(&app).into_iter().map(|w| w.id).collect();
        match ids.len() {
          0 => {}
          1 => {
            self.exposed_app = None;
            commands.push(Command::FocusWindow(ids[0]));
          }
          _ => {
            self.exposed_app = Some(app);
          }
        }
      }
      Message::WindowActivated(window) => {
        self.exposed_app = None;
        commands.push(Command::FocusWindow(window));
      }
      Message::WindowMinimized(window) => {
        commands.push(Command::MinimizeWindow(window));
      }
      // N-3 app switcher over dock-managed windows.
      Message::SwitcherOpen => {
        // Most-recent first: focused window, then the rest in order.
        let mut entries: Vec<SwitcherEntry> = self
          .windows
          .iter()
          .map(|w| SwitcherEntry {
            window: w.id,
            app: w.app.clone(),
            title: w.title.clone(),
          })
          .collect();
        if let Some(f) = self.focused_window {
          if let Some(pos) = entries.iter().position(|e| e.window == f) {
            let item = entries.remove(pos);
            entries.insert(0, item);
          }
        }
        self.switcher.open(entries);
      }
      Message::SwitcherNext => self.switcher.next(),
      Message::SwitcherPrev => self.switcher.prev(),
      Message::SwitcherConfirm => {
        if let Some(window) = self.switcher.confirm() {
          commands.push(Command::FocusWindow(window));
        }
      }
      Message::SwitcherCancel => self.switcher.cancel(),
      // C-9 drag-and-drop: the drag state machine computes the drop target and
      // the resulting reorder/pin message, which is applied recursively.
      Message::DragStart { app, from, pinned } => {
        self.drag.start(app, from, pinned);
      }
      Message::DragHover {
        index,
        pinned_count,
      } => {
        self.drag.hover(index, pinned_count);
      }
      Message::DragHoverNone => self.drag.hover_none(),
      Message::DragCancel => self.drag.cancel(),
      Message::DragDrop => {
        if let Some(next) = self.drag.drop_item() {
          let more = self.update(next);
          commands.extend(more);
        }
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
      WindowEvent::WindowMinimized { id, minimized } => {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
          w.minimized = minimized;
        }
        // Reflect the OS state in the minimize animation (N-4).
        if minimized {
          self.minimize_anim.start_minimize(id);
        } else {
          self.minimize_anim.start_restore(id);
        }
      }
      WindowEvent::WorkspaceChanged(id) => self.current_workspace = id,
      WindowEvent::WorkspaceListChanged(all) => {
        self.workspaces = all;
        if !self
          .workspaces
          .iter()
          .any(|w| w.id == self.current_workspace)
        {
          self.current_workspace = self.workspaces.first().map(|w| w.id).unwrap_or(0);
        }
      }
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
  fn drag_reorders_pinned_and_persists() {
    let mut state = AppState::new(Config::default());
    state.update(Message::PinApp("a".into()));
    state.update(Message::PinApp("b".into()));
    state.update(Message::PinApp("c".into()));

    state.update(Message::DragStart {
      app: "c".into(),
      from: 2,
      pinned: true,
    });
    state.update(Message::DragHover {
      index: 0,
      pinned_count: 3,
    });
    let cmds = state.update(Message::DragDrop);

    assert_eq!(state.pinned, vec!["c", "a", "b"]);
    // The reorder persisted via SaveConfig.
    assert!(cmds.iter().any(
      |c| matches!(c, Command::SaveConfig(cfg) if cfg.dock.pinned_apps == vec!["c", "a", "b"])
    ));
    assert!(!state.drag.is_dragging());
  }

  #[test]
  fn drag_unpinned_into_pinned_section_pins() {
    let mut state = AppState::new(Config::default());
    state.update(Message::PinApp("a".into()));
    state.update(Message::SetApps(vec![app("a"), app("firefox")]));
    state.update(Message::SetWindows(vec![win(1, "firefox")]));

    state.update(Message::DragStart {
      app: "firefox".into(),
      from: 1,
      pinned: false,
    });
    state.update(Message::DragHover {
      index: 0,
      pinned_count: 1,
    });
    state.update(Message::DragDrop);
    assert!(state.pinned.contains(&"firefox".to_string()));
  }

  #[test]
  fn minimize_state_consistent_with_os_and_animates() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetWindows(vec![win(1, "a")]));
    assert!(!state.windows[0].minimized);
    assert!(!state.minimize_anim.is_animating());

    // OS reports the window minimized -> state + animation follow.
    state.update(Message::WindowEvent(WindowEvent::WindowMinimized {
      id: 1,
      minimized: true,
    }));
    assert!(state.windows[0].minimized);
    assert!(state.minimize_anim.is_animating());
    assert_eq!(state.minimize_anim.window, Some(1));
    assert_eq!(
      state.minimize_anim.dir,
      crate::animation::MinimizeDir::Minimize
    );

    // Restoring animates back out and updates state.
    state.update(Message::WindowEvent(WindowEvent::WindowMinimized {
      id: 1,
      minimized: false,
    }));
    assert!(!state.windows[0].minimized);
    assert_eq!(
      state.minimize_anim.dir,
      crate::animation::MinimizeDir::Restore
    );
  }

  #[test]
  fn app_switcher_lists_windows_and_focuses_selection() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetWindows(vec![win(1, "a"), win(2, "b")]));
    state.update(Message::WindowEvent(WindowEvent::WindowFocused(2)));

    state.update(Message::SwitcherOpen);
    assert!(state.switcher.open);
    // Most-recent (focused) window is first, so it's the one highlighted by
    // default-to-previous => confirm should reach the *other* window.
    assert_eq!(state.switcher.entries[0].window, 2);
    assert_eq!(state.switcher.selected().unwrap().window, 1);

    // Confirming focuses the highlighted window and closes the switcher.
    assert_eq!(
      state.update(Message::SwitcherConfirm),
      vec![Command::FocusWindow(1)]
    );
    assert!(!state.switcher.open);

    // Cycling works.
    state.update(Message::SwitcherOpen);
    state.update(Message::SwitcherNext);
    state.update(Message::SwitcherNext);
    assert!(state.switcher.open);
    state.update(Message::SwitcherCancel);
    assert!(!state.switcher.open);
  }

  #[test]
  fn onboarding_first_run_complete_skip_and_restart() {
    let mut state = AppState::new(Config::default());
    // First run: onboarding is shown.
    assert!(state.onboarding_visible());

    // Skipping persists and hides it.
    let cmds = state.update(Message::OnboardingSkip);
    assert!(!state.onboarding_visible());
    assert!(state.config.onboarding.completed);
    assert!(state.config.onboarding.skipped);
    assert!(matches!(&cmds[0], Command::SaveConfig(cfg) if cfg.onboarding.completed));

    // Restarting from settings re-arms onboarding.
    state.update(Message::OnboardingRestart);
    assert!(state.onboarding_visible());
    assert!(!state.config.onboarding.skipped);

    // Completing hides it again.
    state.update(Message::OnboardingComplete);
    assert!(!state.onboarding_visible());
    assert!(!state.config.onboarding.skipped);
  }

  #[test]
  fn tray_items_and_tray_activation() {
    use dock_platform::TrayItem;
    let mut state = AppState::new(Config::default());
    state.update(Message::SetApps(vec![app("firefox")]));
    state.update(Message::SetWidgets(vec![]));
    state.update(Message::SetTray(vec![TrayItem {
      id: "firefox".into(),
      title: "Firefox".into(),
    }]));
    assert_eq!(state.tray.len(), 1);

    // Clicking the tray item activates its owning app: launches it when it has
    // no window yet.
    assert_eq!(
      state.update(Message::TrayActivated("firefox".into())),
      vec![Command::Launch("firefox".into())]
    );

    // With a window open, it focuses that window instead.
    state.update(Message::SetWindows(vec![win(9, "firefox")]));
    assert_eq!(
      state.update(Message::TrayActivated("firefox".into())),
      vec![Command::FocusWindow(9)]
    );
  }

  #[test]
  fn badge_set_and_clear() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetBadge {
      app: "mail".into(),
      count: 4,
    });
    assert_eq!(state.badge_for("mail"), 4);
    // Notifications read/dismissed -> badge clears.
    state.update(Message::ClearBadge("mail".into()));
    assert_eq!(state.badge_for("mail"), 0);
  }

  #[test]
  fn widgets_are_updated_from_host() {
    use dock_plugins::{BuiltinWidget, Widget, WidgetData};
    let mut state = AppState::new(Config::default());
    state.update(Message::SetWidgets(vec![
      Widget {
        kind: BuiltinWidget::Battery,
        data: WidgetData::Battery {
          percent: 80,
          charging: true,
        },
      },
      Widget {
        kind: BuiltinWidget::Clock,
        data: WidgetData::Clock("14:05".into()),
      },
    ]));
    assert_eq!(state.widgets.len(), 2);
    assert_eq!(state.widgets[0].kind, BuiltinWidget::Battery);
  }

  #[test]
  fn activate_app_focuses_single_window_or_exposes_list() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetApps(vec![app("firefox"), app("terminal")]));
    state.update(Message::SetWindows(vec![
      win(1, "firefox"),
      win(2, "firefox"),
      win(3, "terminal"),
    ]));

    // Single-window app -> focus its window directly (no list).
    assert_eq!(
      state.update(Message::ActivateApp("terminal".into())),
      vec![Command::FocusWindow(3)]
    );
    assert!(state.exposed_app.is_none());

    // Multi-window app -> opens its window list instead of focusing.
    assert!(state
      .update(Message::ActivateApp("firefox".into()))
      .is_empty());
    assert_eq!(state.exposed_app.as_deref(), Some("firefox"));

    // Selecting a window from that list focuses it (within 150ms: it is an
    // immediate command) and clears the list.
    assert_eq!(
      state.update(Message::WindowActivated(2)),
      vec![Command::FocusWindow(2)]
    );
    assert!(state.exposed_app.is_none());
  }

  #[test]
  fn multi_window_app_groups_under_one_item_and_exposes_all_windows() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetApps(vec![app("firefox")]));
    state.update(Message::SetWindows(vec![
      win(1, "firefox"),
      win(2, "firefox"),
      win(3, "firefox"),
      win(4, "terminal"),
    ]));

    // One dock item for the 3-window app, with a count of 3.
    let items = state.dock_items();
    let firefox = items.iter().find(|i| i.app.id == "firefox").unwrap();
    assert_eq!(firefox.window_count, 3);
    assert_eq!(items.iter().filter(|i| i.app.id == "firefox").count(), 1);

    // Exposing shows all of its windows.
    assert_eq!(state.windows_for("firefox").len(), 3);
    state.update(Message::ExposeWindows("firefox".into()));
    assert_eq!(state.exposed_app.as_deref(), Some("firefox"));

    // Picking a window focuses it and clears the exposure.
    assert_eq!(
      state.update(Message::WindowActivated(2)),
      vec![Command::FocusWindow(2)]
    );
    assert!(state.exposed_app.is_none());

    // Minimizing from the exposed list emits a minimize command.
    assert_eq!(
      state.update(Message::WindowMinimized(1)),
      vec![Command::MinimizeWindow(1)]
    );

    // Clearing with an empty app name.
    state.update(Message::ExposeWindows("firefox".into()));
    state.update(Message::ExposeWindows(String::new()));
    assert!(state.exposed_app.is_none());
  }

  #[test]
  fn hover_reveals_previews_and_preview_actions_emit_commands() {
    let mut state = AppState::new(Config::default());
    state.update(Message::HoverApp(Some("firefox".into())));
    assert!(!state.hover.previews_due());
    state.update(Message::HoverAdvanced(250));
    assert!(state.hover.previews_due());

    // Previews can be populated, and their actions emit the right commands.
    state.update(Message::SetPreviews {
      app: "firefox".into(),
      previews: vec![crate::preview::Preview {
        window: 7,
        title: "Tab 1".into(),
        thumbnail: Some(dock_platform::Thumbnail {
          width: 1,
          height: 1,
          rgba: vec![255, 0, 0, 255],
        }),
      }],
    });
    assert_eq!(state.previews["firefox"].len(), 1);
    assert_eq!(
      state.update(Message::PreviewFocus(7)),
      vec![Command::FocusWindow(7)]
    );
    assert_eq!(
      state.update(Message::PreviewMinimize(7)),
      vec![Command::MinimizeWindow(7)]
    );

    // Changing the window set clears stale previews.
    state.update(Message::SetWindows(vec![]));
    assert!(state.previews.is_empty());
    // Leaving hover clears it.
    state.update(Message::HoverApp(None));
    assert!(!state.hover.previews_due());
  }

  #[test]
  fn auto_hide_toggle_persists_and_announces() {
    let mut state = AppState::new(Config::default());
    assert!(!state.config.dock.auto_hide);
    assert!(state.auto_hide.is_visible());

    let cmds = state.update(Message::SetAutoHide(true));
    assert!(state.config.dock.auto_hide);
    assert!(matches!(&cmds[0], Command::SaveConfig(cfg) if cfg.dock.auto_hide));
    assert!(state.auto_hide.is_enabled());
  }

  #[test]
  fn auto_hide_responds_to_pointer() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetAutoHide(true));
    // Hidden initially, then shows immediately at the edge.
    state.update(Message::PointerMoved {
      zone: crate::layout::PointerZone::AtEdge,
      delta_ms: 16,
    });
    assert!(state.auto_hide.is_visible());
    // Away for 100ms -> still visible; another 50ms -> hides.
    state.update(Message::PointerMoved {
      zone: crate::layout::PointerZone::Away,
      delta_ms: 100,
    });
    assert!(state.auto_hide.is_visible());
    state.update(Message::PointerMoved {
      zone: crate::layout::PointerZone::Away,
      delta_ms: 50,
    });
    assert!(!state.auto_hide.is_visible());
  }

  #[test]
  fn applying_config_updates_auto_hide() {
    let mut state = AppState::new(Config::default());
    let mut cfg = Config::default();
    cfg.dock.auto_hide = true;
    state.update(Message::ApplyConfig(cfg));
    assert!(state.auto_hide.is_enabled());
    assert!(!state.auto_hide.is_visible());
  }

  #[test]
  fn running_apps_appear_automatically() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetApps(vec![app("firefox"), app("terminal")]));
    // No windows -> no running apps, no pinned -> empty dock.
    assert!(state.dock_items().is_empty());

    // A window opens -> the app appears automatically and is marked running.
    state.update(Message::SetWindows(vec![win(1, "firefox")]));
    let items = state.dock_items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].app.id, "firefox");
    assert!(items[0].running);
    assert_eq!(items[0].window_count, 1);

    // A running app with no catalog entry still appears (synthesized info).
    state.update(Message::SetWindows(vec![
      win(1, "firefox"),
      win(2, "unknown-app"),
    ]));
    let items = state.dock_items();
    let unknown = items.iter().find(|i| i.app.id == "unknown-app").unwrap();
    assert!(unknown.running);
    assert_eq!(unknown.window_count, 1);

    // Closing the window removes the running app again.
    state.update(Message::WindowEvent(WindowEvent::WindowClosed(1)));
    state.update(Message::WindowEvent(WindowEvent::WindowClosed(2)));
    let items = state.dock_items();
    assert!(!items.iter().any(|i| i.app.id == "firefox"));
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
