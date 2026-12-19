//! Context (right-click) menu model (feature S-1).
//!
//! Right-clicking an app offers actions that map onto the core messages:
//! quit, pin/unpin, and new window (where the OS supports it).

use crate::message::Message;

/// An action offered in an app's context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
  Quit,
  Pin,
  Unpin,
  NewWindow,
}

/// A context menu entry with its label and action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
  pub label: String,
  pub action: MenuAction,
}

/// Build the context menu for an app given whether it is currently pinned.
pub fn app_menu(app_id: &str, app_name: &str, pinned: bool) -> Vec<MenuItem> {
  let mut items = Vec::new();
  if pinned {
    items.push(MenuItem {
      label: format!("Unpin {app_name}"),
      action: MenuAction::Unpin,
    });
  } else {
    items.push(MenuItem {
      label: format!("Pin {app_name}"),
      action: MenuAction::Pin,
    });
  }
  items.push(MenuItem {
    label: "New Window".to_string(),
    action: MenuAction::NewWindow,
  });
  items.push(MenuItem {
    label: format!("Quit {app_name}"),
    action: MenuAction::Quit,
  });
  let _ = app_id;
  items
}

/// Turn a chosen menu action into the core message that performs it (S-1).
///
/// The menu action takes effect via a single update (well within 500ms).
pub fn message_for(action: MenuAction, app_id: &str) -> Message {
  match action {
    MenuAction::Quit => Message::QuitApp(app_id.to_string()),
    MenuAction::Pin => Message::PinApp(app_id.to_string()),
    MenuAction::Unpin => Message::UnpinApp(app_id.to_string()),
    MenuAction::NewWindow => Message::LaunchApp(app_id.to_string()),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unpinned_app_menu_has_pin_new_window_quit() {
    let items = app_menu("firefox", "Firefox", false);
    let actions: Vec<MenuAction> = items.iter().map(|i| i.action).collect();
    assert_eq!(
      actions,
      vec![MenuAction::Pin, MenuAction::NewWindow, MenuAction::Quit]
    );
    assert!(items[0].label.contains("Pin"));
    assert!(items[2].label.contains("Quit"));
  }

  #[test]
  fn pinned_app_menu_offers_unpin() {
    let items = app_menu("firefox", "Firefox", true);
    assert_eq!(items[0].action, MenuAction::Unpin);
    assert!(items[0].label.contains("Unpin"));
  }

  #[test]
  fn actions_map_to_messages() {
    assert_eq!(
      message_for(MenuAction::Quit, "x"),
      Message::QuitApp("x".into())
    );
    assert_eq!(
      message_for(MenuAction::Pin, "x"),
      Message::PinApp("x".into())
    );
    assert_eq!(
      message_for(MenuAction::Unpin, "x"),
      Message::UnpinApp("x".into())
    );
    assert_eq!(
      message_for(MenuAction::NewWindow, "x"),
      Message::LaunchApp("x".into())
    );
  }
}
