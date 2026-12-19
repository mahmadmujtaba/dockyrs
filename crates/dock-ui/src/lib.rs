//! iced views, animations, and the transparent dock surface (features C-6,
//! C-8, U-1..U-2, S-4).
//!
//! The iced application is wired up incrementally. This module currently
//! exposes view-model helpers that turn `dock-core` state into render-ready
//! data so they can be tested independently of the iced runtime.

use dock_core::state::{AppState, DockItem};

#[cfg(feature = "ui")]
mod dock_app;

#[cfg(feature = "ui")]
mod dock_view;

#[cfg(feature = "ui")]
mod launcher;

#[cfg(feature = "ui")]
pub use dock_view::{
  drop_indicator_index, minimize_box_size, previews_visible, shows_pin_target,
  shows_running_indicator, view_app_switcher, view_context_menu, view_dock, view_dock_magnified,
  view_preview_list, view_window_list, view_workspace_switcher, window_list_visible,
};

#[cfg(feature = "ui")]
pub use launcher::{Launcher, LauncherMessage};

/// Run the real dock window: borderless, transparent, always-on-top, edge-pinned,
/// with icon rendering, hover magnification and click-to-launch/focus.
///
/// Takes the backend as an `Arc` so background refresh tasks can query it.
#[cfg(feature = "ui")]
pub fn run_dock(
  state: AppState,
  platform: std::sync::Arc<dyn dock_platform::Platform>,
  config_path: Option<std::path::PathBuf>,
) -> iced::Result {
  use dock_app::{DockApp, DockAppMessage};
  let settings = dock_app::dock_window_settings(&state.config);

  struct App {
    inner: DockApp,
  }
  impl App {
    fn update(&mut self, msg: DockAppMessage) -> iced::Task<DockAppMessage> {
      self.inner.update(msg)
    }
    fn view(&self) -> iced::Element<'_, DockAppMessage> {
      self.inner.view()
    }
    fn subscription(&self) -> iced::Subscription<DockAppMessage> {
      // Drive animations at ~60fps while something is animating; otherwise tick
      // slowly (timers only) to keep idle CPU low.
      let ticks = if self.inner.is_animating() {
        iced::window::frames().map(DockAppMessage::Frame)
      } else {
        iced::time::every(std::time::Duration::from_millis(100)).map(|_| DockAppMessage::Tick(100))
      };
      // Learn the dock window's id when it opens (needed to resize it).
      let opened = iced::window::open_events().map(DockAppMessage::WindowId);
      // React to the window being resized (e.g. scale change / hotplug).
      let resized = iced::event::listen_with(|event, _status, _window| match event {
        iced::Event::Window(iced::window::Event::Resized(size)) => {
          Some(DockAppMessage::WindowResized(size))
        }
        // A scale-factor change (display/DPI change, U-3/U-4) re-checks the
        // monitor size and re-places the dock.
        iced::Event::Window(iced::window::Event::Rescaled(_)) => {
          Some(DockAppMessage::MonitorRefresh)
        }
        _ => None,
      });
      // Keyboard navigation (A-1): left/right/home/end/enter/escape.
      let keys = iced::event::listen_with(|event, _status, _window| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) => {
          Some(DockAppMessage::Key(key))
        }
        _ => None,
      });
      iced::Subscription::batch([ticks, opened, resized, keys])
    }
  }

  let state_cell = std::cell::RefCell::new(Some(state));
  let platform_cell = std::cell::RefCell::new(Some(platform));
  let path_cell = std::cell::RefCell::new(Some(config_path));
  let boot = move || {
    let state = state_cell.borrow_mut().take().expect("boot once");
    let platform = platform_cell.borrow_mut().take().expect("platform once");
    let path = path_cell.borrow_mut().take().flatten();
    (
      App {
        inner: DockApp::new(state, platform, path),
      },
      iced::Task::none(),
    )
  };
  iced::application(boot, App::update, App::view)
    .subscription(App::subscription)
    // A transparent window background so only the dock pill is painted.
    .style(|_state, _theme| iced::theme::Style {
      background_color: iced::Color::TRANSPARENT,
      text_color: iced::Color::WHITE,
    })
    .title("dockyrs")
    .window(settings)
    .run()
}

/// Run the iced launcher for the given app state (features C-1, C-2).
///
/// Persists pin/unpin changes to `config_path`; on selection it prints the
/// chosen app id to stdout and exits, so a host can launch it.
#[cfg(feature = "ui")]
pub fn run_launcher(state: AppState, config_path: std::path::PathBuf) -> iced::Result {
  use dock_core::command::Command;
  use iced::application;

  struct App {
    launcher: Launcher,
    config_path: std::path::PathBuf,
  }

  impl App {
    fn update(&mut self, msg: LauncherMessage) -> iced::Task<LauncherMessage> {
      let (task, selected, commands) = self.launcher.update(msg);
      for cmd in commands {
        if let Command::SaveConfig(cfg) = cmd {
          if let Err(e) = dock_core::storage::save_config(&self.config_path, &cfg) {
            eprintln!("failed to save config: {e}");
          }
        }
      }
      if let Some(id) = selected {
        // Exit after printing so the host can launch the chosen app.
        println!("{id}");
        std::process::exit(0);
      }
      task
    }

    fn view(&self) -> iced::Element<'_, LauncherMessage> {
      self.launcher.view()
    }
  }

  let state = std::cell::RefCell::new(Some(state));
  let config_path = std::cell::RefCell::new(Some(config_path));
  let boot = move || -> (App, iced::Task<LauncherMessage>) {
    let state = state.borrow_mut().take().expect("boot called once");
    let config_path = config_path
      .borrow_mut()
      .take()
      .expect("config path set once");
    (
      App {
        launcher: Launcher::new(state),
        config_path,
      },
      iced::Task::none(),
    )
  };

  application(boot, App::update, App::view)
    .title("dockyrs launcher")
    .window_size((420.0, 560.0))
    .run()
}

/// A render-ready representation of one dock entry.
#[derive(Debug, Clone, PartialEq)]
pub struct DockEntryView {
  pub id: String,
  pub name: String,
  pub icon: Option<String>,
  /// Resolved icon file path (from the freedesktop icon theme) for rendering.
  pub icon_path: Option<std::path::PathBuf>,
  pub pinned: bool,
  pub running: bool,
  pub window_count: usize,
  pub badge: u32,
}

/// Build accessibility nodes for the current dock entries (A-2).
pub fn a11y_nodes(state: &AppState) -> Vec<dock_core::a11y::A11yNode> {
  build_entries(state)
    .into_iter()
    .map(|e| {
      dock_core::a11y::item_node(&e.name, e.pinned, e.running, e.window_count, e.badge, false)
    })
    .collect()
}

/// Whether the onboarding flow should be shown (A-3).
pub fn onboarding_visible(state: &AppState) -> bool {
  state.onboarding_visible()
}

/// Documented keyboard shortcuts (A-1).
pub fn keyboard_shortcuts() -> Vec<(&'static str, &'static str)> {
  vec![
    ("Left / Right", "Move focus between dock items"),
    ("Home / End", "Jump to first / last item"),
    ("Enter / Space", "Activate the focused item"),
    ("Context Menu / Shift+F10", "Open the focused item's menu"),
    ("Escape", "Close menus and overlays"),
  ]
}

/// A render-ready tray item (S-2).
#[derive(Debug, Clone, PartialEq)]
pub struct TrayItemView {
  pub id: String,
  pub title: String,
}

/// Build the tray item views from state (S-2).
pub fn build_tray(state: &AppState) -> Vec<TrayItemView> {
  state
    .tray
    .iter()
    .map(|t| TrayItemView {
      id: t.id.clone(),
      title: t.title.clone(),
    })
    .collect()
}

/// A render-ready widget (S-4).
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetView {
  Battery {
    percent: u8,
    charging: bool,
    label: String,
  },
  Clock {
    text: String,
  },
  QuickToggles {
    toggles: Vec<(String, bool)>,
  },
}

/// Build widget views from state (S-4).
pub fn build_widgets(state: &AppState) -> Vec<WidgetView> {
  use dock_plugins::WidgetData;
  state
    .widgets
    .iter()
    .map(|w| match &w.data {
      WidgetData::Battery { percent, charging } => WidgetView::Battery {
        percent: *percent,
        charging: *charging,
        label: format!("{}{}%", if *charging { "⚡" } else { "" }, percent),
      },
      WidgetData::Clock(text) => WidgetView::Clock { text: text.clone() },
      WidgetData::QuickToggles(toggles) => WidgetView::QuickToggles {
        toggles: toggles.clone(),
      },
    })
    .collect()
}

/// A render-ready theme option (U-1).
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeOption {
  pub id: String,
  pub name: String,
  pub selected: bool,
}

/// List the built-in themes, flagging the configured one (U-1).
pub fn theme_options(state: &AppState) -> Vec<ThemeOption> {
  let current = &state.config.appearance.theme;
  dock_core::theme::Theme::builtins()
    .into_iter()
    .map(|t| ThemeOption {
      selected: &t.id == current,
      id: t.id,
      name: t.name,
    })
    .collect()
}

/// List the built-in icon packs, flagging the configured one (U-1).
pub fn icon_pack_options(state: &AppState) -> Vec<ThemeOption> {
  let current = &state.config.appearance.icon_pack;
  dock_core::theme::IconPack::builtins()
    .into_iter()
    .map(|p| ThemeOption {
      selected: &p.id == current,
      id: p.id,
      name: p.name,
    })
    .collect()
}

/// Resolve the effective appearance for a display at its DPI scale (U-1..U-4).
pub fn resolved_appearance(
  state: &AppState,
  display: &str,
  scale_factor: f64,
) -> dock_core::theme::ResolvedAppearance {
  dock_core::theme::appearance_for_display(&state.config, display, scale_factor)
}

/// A render-ready workspace switch entry (N-1).
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceEntryView {
  pub id: u64,
  pub name: String,
  pub current: bool,
}

/// Build the workspace switcher entries from the core state (N-1).
pub fn build_workspaces(state: &AppState) -> Vec<WorkspaceEntryView> {
  state
    .workspaces
    .iter()
    .map(|w| WorkspaceEntryView {
      id: w.id,
      name: w.name.clone(),
      current: w.id == state.current_workspace,
    })
    .collect()
}

/// Build render-ready entries from the core state.
pub fn build_entries(state: &AppState) -> Vec<DockEntryView> {
  state
    .dock_items()
    .into_iter()
    .map(|item| entry_from_item(state, item))
    .collect()
}

/// An entry in the app launcher (C-1).
#[derive(Debug, Clone, PartialEq)]
pub struct LauncherEntryView {
  pub id: String,
  pub name: String,
  pub icon: Option<String>,
}

/// Filter the installed apps for the launcher by a case-insensitive query,
/// matching on app name or id, sorted by name.
pub fn launcher_entries(state: &AppState, query: &str) -> Vec<LauncherEntryView> {
  let needle = query.trim().to_lowercase();
  let mut entries: Vec<LauncherEntryView> = state
    .apps
    .iter()
    .filter(|app| {
      needle.is_empty()
        || app.name.to_lowercase().contains(&needle)
        || app.id.to_lowercase().contains(&needle)
    })
    .map(|app| LauncherEntryView {
      id: app.id.clone(),
      name: app.name.clone(),
      icon: app.icon.clone(),
    })
    .collect();
  entries.sort_by_key(|e| e.name.to_lowercase());
  entries
}

fn entry_from_item(state: &AppState, item: DockItem) -> DockEntryView {
  let badge = state.badges.get(&item.app.id).copied().unwrap_or(0);
  let icon_path = item
    .app
    .icon
    .as_deref()
    .and_then(dock_core::icons::resolve_icon)
    .or_else(|| dock_core::icons::resolve_icon(&item.app.id));
  DockEntryView {
    id: item.app.id,
    name: item.app.name,
    icon: item.app.icon,
    icon_path,
    pinned: item.pinned,
    running: item.running,
    window_count: item.window_count,
    badge,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use dock_core::config::Config;
  use dock_core::message::Message;
  use dock_platform::{AppInfo, WindowInfo};

  #[test]
  fn tray_badges_and_widgets_view_models() {
    use dock_platform::TrayItem;
    use dock_plugins::{BuiltinWidget, Widget, WidgetData};
    let mut state = AppState::new(Config::default());
    state.update(Message::SetTray(vec![TrayItem {
      id: "blueman".into(),
      title: "Bluetooth".into(),
    }]));
    assert_eq!(build_tray(&state).len(), 1);

    state.update(Message::SetBadge {
      app: "mail".into(),
      count: 2,
    });
    assert_eq!(state.badge_for("mail"), 2);
    state.update(Message::ClearBadge("mail".into()));
    assert_eq!(state.badge_for("mail"), 0);

    state.update(Message::SetWidgets(vec![
      Widget {
        kind: BuiltinWidget::Battery,
        data: WidgetData::Battery {
          percent: 75,
          charging: true,
        },
      },
      Widget {
        kind: BuiltinWidget::Clock,
        data: WidgetData::Clock("09:30".into()),
      },
      Widget {
        kind: BuiltinWidget::QuickToggles,
        data: WidgetData::QuickToggles(vec![("WIFI".into(), true)]),
      },
    ]));
    let widgets = build_widgets(&state);
    assert_eq!(widgets.len(), 3);
    match &widgets[0] {
      WidgetView::Battery {
        percent,
        charging,
        label,
      } => {
        assert_eq!(*percent, 75);
        assert!(charging);
        assert!(label.contains("75%"));
      }
      _ => panic!("expected battery"),
    }
  }

  #[test]
  fn context_menu_lists_app_actions() {
    let items = dock_core::menu::app_menu("firefox", "Firefox", true);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels[0].contains("Unpin"));
    assert!(labels.contains(&"New Window"));
    assert!(labels.last().unwrap().contains("Quit"));
  }

  #[test]
  fn theme_and_icon_pack_options_mark_selection() {
    let mut state = AppState::new(Config::default());
    let themes = theme_options(&state);
    assert!(themes.len() >= 2);
    assert!(themes.iter().find(|t| t.id == "default").unwrap().selected);
    assert!(!themes.iter().find(|t| t.id == "light").unwrap().selected);

    // Applying a new theme (live) updates the selection.
    let mut appearance = state.config.appearance.clone();
    appearance.theme = "light".into();
    state.update(Message::SetAppearance(appearance));
    let themes = theme_options(&state);
    assert!(themes.iter().find(|t| t.id == "light").unwrap().selected);

    let packs = icon_pack_options(&state);
    assert!(packs.len() >= 2);
    assert!(packs.iter().find(|p| p.id == "system").unwrap().selected);
  }

  #[test]
  fn resolved_appearance_honours_display_dpi_and_overrides() {
    let mut state = AppState::new(Config::default());
    // 200% display: 48px icons -> 96px, spacing 8 -> 16.
    let r = resolved_appearance(&state, "DP-1", 2.0);
    assert_eq!(r.icon_size, 96);
    assert_eq!(r.spacing, 16);

    // Per-display override (U-3).
    state.config.displays.insert(
      "HDMI-1".into(),
      dock_core::config::DisplayConfig {
        position: None,
        theme: Some("midnight".into()),
        icon_size: Some(32),
        spacing: None,
        scale_factor: None,
      },
    );
    let r = resolved_appearance(&state, "HDMI-1", 1.0);
    assert_eq!(r.theme.id, "midnight");
    assert_eq!(r.icon_size, 32);
  }

  #[test]
  fn workspace_switcher_highlights_current_and_updates_live() {
    use dock_platform::WorkspaceInfo;
    let mut state = AppState::new(Config::default());
    state.update(Message::SetWorkspaces {
      current: 1,
      all: vec![
        WorkspaceInfo {
          id: 0,
          name: "1".into(),
        },
        WorkspaceInfo {
          id: 1,
          name: "2".into(),
        },
      ],
    });
    let entries = build_workspaces(&state);
    assert_eq!(entries.len(), 2);
    assert!(!entries[0].current);
    assert!(entries[1].current);

    // Live update when the current workspace changes.
    state.update(Message::WindowEvent(
      dock_platform::WindowEvent::WorkspaceChanged(0),
    ));
    let entries = build_workspaces(&state);
    assert!(entries[0].current);
    assert!(!entries[1].current);

    // A workspace list change is reflected.
    state.update(Message::WindowEvent(
      dock_platform::WindowEvent::WorkspaceListChanged(vec![WorkspaceInfo {
        id: 0,
        name: "Main".into(),
      }]),
    ));
    let entries = build_workspaces(&state);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Main");
  }

  #[test]
  fn entries_include_badges_and_counts() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetApps(vec![AppInfo {
      id: "mail".into(),
      name: "Mail".into(),
      icon: None,
    }]));
    state.update(Message::SetWindows(vec![WindowInfo {
      id: 1,
      app: "mail".into(),
      title: "Inbox".into(),
      minimized: false,
      focused: false,
    }]));
    state.update(Message::SetBadge {
      app: "mail".into(),
      count: 3,
    });

    let entries = build_entries(&state);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].window_count, 1);
    assert_eq!(entries[0].badge, 3);
  }

  #[test]
  fn launcher_filters_by_name_and_id() {
    let mut state = AppState::new(Config::default());
    state.update(Message::SetApps(vec![
      AppInfo {
        id: "org.mozilla.firefox".into(),
        name: "Firefox".into(),
        icon: None,
      },
      AppInfo {
        id: "org.gnome.terminal".into(),
        name: "Terminal".into(),
        icon: None,
      },
      AppInfo {
        id: "com.example.term2".into(),
        name: "Term2".into(),
        icon: None,
      },
    ]));

    assert_eq!(launcher_entries(&state, "").len(), 3);
    let firefox = launcher_entries(&state, "FIRE");
    assert_eq!(firefox.len(), 1);
    assert_eq!(firefox[0].id, "org.mozilla.firefox");
    // Matches by id too.
    let term = launcher_entries(&state, "terminal");
    assert_eq!(term.len(), 1);
  }
}
