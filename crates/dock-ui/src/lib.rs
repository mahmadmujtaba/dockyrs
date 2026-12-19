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
}
