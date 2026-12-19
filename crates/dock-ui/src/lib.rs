//! iced views, animations, and the transparent dock surface (features C-6,
//! C-8, U-1..U-2, S-4).
//!
//! The iced application is wired up incrementally. This module currently
//! exposes view-model helpers that turn `dock-core` state into render-ready
//! data so they can be tested independently of the iced runtime.

use dock_core::state::{AppState, DockItem};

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

/// Run the iced dock view showing entries with running indicators (C-3, C-7),
/// auto-hide visibility (C-4), and window previews (C-6).
#[cfg(feature = "ui")]
pub fn run_dock(state: AppState) -> iced::Result {
  struct DockApp {
    entries: Vec<DockEntryView>,
    auto_hide: dock_core::layout::AutoHide,
    hover: dock_core::preview::HoverState,
    previews: std::collections::HashMap<String, Vec<dock_core::preview::Preview>>,
    /// The app whose window list is exposed, with its windows (C-7).
    exposed: Option<(String, Vec<(dock_platform::WindowId, String)>)>,
    /// Index of the hovered dock icon for magnification (C-8).
    hovered_index: Option<usize>,
    /// Magnification parameters (C-8).
    magnify: dock_core::animation::MagnifyConfig,
    /// Eased magnification amount 0..1 (C-8).
    magnify_amount: dock_core::animation::Animation,
    /// Drag-and-drop state (C-9).
    drag: dock_core::drag::DragState,
    /// Workspace switcher entries (N-1).
    workspaces: Vec<WorkspaceEntryView>,
    /// App switcher state (N-3).
    switcher: dock_core::switcher::Switcher,
    /// Minimize animation (N-4).
    minimize_anim: dock_core::animation::MinimizeAnim,
  }
  impl DockApp {
    fn update(&mut self, msg: DockMessage) -> iced::Task<DockMessage> {
      match msg {
        DockMessage::Pointer { zone, delta_ms } => {
          self.auto_hide.advance(zone, delta_ms);
        }
        DockMessage::Hover(app) => {
          self.hover.hover(app);
        }
        DockMessage::HoverAdvanced(delta_ms) => {
          self.hover.advance(delta_ms);
        }
        DockMessage::PreviewFocus(_) | DockMessage::PreviewMinimize(_) => {
          // Commands are dispatched by the host (see dock-core Message).
        }
        DockMessage::ExposeWindows(app, windows) => {
          self.exposed = if app.is_empty() {
            None
          } else {
            Some((app, windows))
          };
        }
        DockMessage::WindowActivated(_) | DockMessage::WindowMinimized(_) => {
          self.exposed = None;
        }
        DockMessage::HoverIndex(index) => {
          self.hovered_index = index;
          // Ease magnification in when hovering, out when leaving.
          self
            .magnify_amount
            .set_target(if index.is_some() { 1.0 } else { 0.0 });
        }
        DockMessage::Tick(delta_ms) => {
          self.magnify_amount.advance(delta_ms);
        }
        DockMessage::DragStart { app, from, pinned } => {
          self.drag.start(app, from, pinned);
        }
        DockMessage::DragHover {
          index,
          pinned_count,
        } => {
          self.drag.hover(index, pinned_count);
        }
        DockMessage::DragHoverNone => self.drag.hover_none(),
        DockMessage::DragCancel => self.drag.cancel(),
        DockMessage::DragDrop => {
          // The host applies the resulting reorder/pin message via dock-core.
          let _ = self.drag.drop_item();
        }
        DockMessage::SelectWorkspace(_) => {
          // The host dispatches Command::SwitchWorkspace.
        }
        DockMessage::SwitcherOpen(entries) => self.switcher.open(entries),
        DockMessage::SwitcherNext => self.switcher.next(),
        DockMessage::SwitcherPrev => self.switcher.prev(),
        DockMessage::SwitcherConfirm => {
          let _ = self.switcher.confirm();
        }
        DockMessage::SwitcherConfirmWindow(_id) => {
          let _ = self.switcher.confirm();
        }
        DockMessage::SwitcherCancel => self.switcher.cancel(),
        DockMessage::MinimizeTick(delta) => {
          self.minimize_anim.advance(delta);
        }
      }
      iced::Task::none()
    }
    fn view(&self) -> iced::Element<'_, DockMessage> {
      let switcher = view_workspace_switcher(&self.workspaces, DockMessage::SelectWorkspace);
      // N-3: app switcher overlay when open.
      if self.switcher.open {
        let overlay = view_app_switcher(
          &self.switcher.entries,
          self.switcher.index,
          DockMessage::SwitcherConfirmWindow,
        );
        return iced::widget::column![overlay].into();
      }
      let dock = view_dock_magnified(
        &self.entries,
        self.auto_hide.is_visible(),
        self.hovered_index,
        self.magnify,
        self.magnify_amount.value,
      );
      // C-7: window list for an exposed multi-window app.
      if let Some((app, windows)) = &self.exposed {
        let count = self
          .entries
          .iter()
          .find(|e| &e.id == app)
          .map(|e| e.window_count)
          .unwrap_or(windows.len());
        if window_list_visible(count, true) {
          let list = view_window_list::<DockMessage>(
            windows,
            DockMessage::WindowActivated,
            DockMessage::WindowMinimized,
          );
          return iced::widget::column![list, dock].into();
        }
      }
      if previews_visible(&self.hover) {
        if let Some(app) = &self.hover.app {
          if let Some(previews) = self.previews.get(app) {
            let list = view_preview_list::<DockMessage>(
              previews,
              DockMessage::PreviewFocus,
              DockMessage::PreviewMinimize,
            );
            return iced::widget::column![switcher, list, dock].into();
          }
        }
      }
      iced::widget::column![switcher, dock].into()
    }
  }
  let entries = build_entries(&state);
  let auto_hide = dock_core::layout::AutoHide::new(state.config.dock.auto_hide);
  let boot = move || {
    (
      DockApp {
        entries: entries.clone(),
        auto_hide: auto_hide.clone(),
        hover: dock_core::preview::HoverState::default(),
        previews: std::collections::HashMap::new(),
        exposed: None,
        hovered_index: None,
        magnify: dock_core::animation::MagnifyConfig::default(),
        magnify_amount: dock_core::animation::Animation::new(0.0, 150.0),
        drag: dock_core::drag::DragState::new(),
        workspaces: build_workspaces(&state),
        switcher: dock_core::switcher::Switcher::new(),
        minimize_anim: dock_core::animation::MinimizeAnim::new(200.0),
      },
      iced::Task::none(),
    )
  };
  iced::application(boot, DockApp::update, DockApp::view)
    .title("dockyrs")
    .window_size((480.0, 140.0))
    .run()
}

#[cfg(feature = "ui")]
#[derive(Debug, Clone)]
pub enum DockMessage {
  /// Pointer moved; advance auto-hide visibility (C-4).
  Pointer {
    zone: dock_core::layout::PointerZone,
    delta_ms: u64,
  },
  /// The user hovered an app (or left all apps) (C-6).
  Hover(Option<String>),
  /// Time advanced while hovering, to reveal previews within budget (C-6).
  HoverAdvanced(u64),
  /// Click a preview -> focus that window (C-6).
  PreviewFocus(dock_platform::WindowId),
  /// Click a preview's minimize control (C-6).
  PreviewMinimize(dock_platform::WindowId),
  /// Expose an app's windows (C-7); empty app clears it.
  ExposeWindows(String, Vec<(dock_platform::WindowId, String)>),
  /// Pick a window from the exposed list (C-7).
  WindowActivated(dock_platform::WindowId),
  /// Minimize a window from the exposed list (C-7).
  WindowMinimized(dock_platform::WindowId),
  /// Hovered dock icon index for magnification (C-8).
  HoverIndex(Option<usize>),
  /// Advance animations by `delta_ms` (C-8).
  Tick(f64),
  /// Begin dragging an item (C-9).
  DragStart {
    app: String,
    from: usize,
    pinned: bool,
  },
  /// Pointer moved over a dock slot while dragging (C-9).
  DragHover {
    index: usize,
    pinned_count: usize,
  },
  /// Pointer left the dock while dragging (C-9).
  DragHoverNone,
  /// Cancel the drag (C-9).
  DragCancel,
  /// Drop the dragged item (C-9).
  DragDrop,
  /// Switch to a workspace (N-1).
  SelectWorkspace(u64),
  /// Open the app switcher with the given window list (N-3).
  SwitcherOpen(Vec<dock_core::switcher::SwitcherEntry>),
  /// Cycle the app switcher highlight (N-3).
  SwitcherNext,
  SwitcherPrev,
  /// Confirm the highlighted app-switcher window (N-3).
  SwitcherConfirm,
  /// Pick a specific window from the app switcher (N-3).
  SwitcherConfirmWindow(dock_platform::WindowId),
  /// Cancel the app switcher (N-3).
  SwitcherCancel,
  /// Advance the minimize animation (N-4).
  MinimizeTick(f64),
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
  DockEntryView {
    id: item.app.id,
    name: item.app.name,
    icon: item.app.icon,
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
