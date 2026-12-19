//! iced views, animations, and the transparent dock surface (features C-6,
//! C-8, U-1..U-2, S-4).
//!
//! The iced application is wired up incrementally. This module currently
//! exposes view-model helpers that turn `dock-core` state into render-ready
//! data so they can be tested independently of the iced runtime.

use dock_core::state::{AppState, DockItem};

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
