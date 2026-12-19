//! Accessibility descriptions for dock items (feature A-2).
//!
//! Produces an accessible name, role, and state for each item, and a spoken
//! announcement string, so the UI/OS accessibility layer can expose them to
//! screen readers.

/// The accessibility role of a dock element (A-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
  Button,
  Menu,
  MenuItem,
  ListItem,
}

impl Role {
  pub fn as_str(&self) -> &'static str {
    match self {
      Role::Button => "button",
      Role::Menu => "menu",
      Role::MenuItem => "menu item",
      Role::ListItem => "list item",
    }
  }
}

/// Accessible state of a dock item.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct A11yState {
  pub pinned: bool,
  pub running: bool,
  pub window_count: usize,
  pub badge: u32,
  pub focused: bool,
}

/// An accessibility node for a dock entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct A11yNode {
  pub name: String,
  pub role: Role,
  pub description: String,
  pub state: A11yState,
}

/// Build the accessibility node for a dock item (A-2).
///
/// The accessible name is the app name; the description carries the state so a
/// screen reader announces it: e.g. "Firefox, running, 2 windows, 3
/// notifications, pinned".
pub fn item_node(
  name: &str,
  pinned: bool,
  running: bool,
  window_count: usize,
  badge: u32,
  focused: bool,
) -> A11yNode {
  let state = A11yState {
    pinned,
    running,
    window_count,
    badge,
    focused,
  };
  let mut parts: Vec<String> = Vec::new();
  if focused {
    parts.push("focused".to_string());
  }
  parts.push(if running { "running" } else { "not running" }.to_string());
  if window_count > 1 {
    parts.push(format!("{window_count} windows"));
  }
  if badge > 0 {
    parts.push(format!("{badge} notifications"));
  }
  if pinned {
    parts.push("pinned".to_string());
  }
  A11yNode {
    name: name.to_string(),
    role: Role::Button,
    description: parts.join(", "),
    state,
  }
}

/// The string a screen reader announces for a node: "name, description".
pub fn announcement(node: &A11yNode) -> String {
  format!("{}, {}", node.name, node.description)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn item_node_includes_state_in_description() {
    let node = item_node("Firefox", true, true, 2, 3, false);
    assert_eq!(node.name, "Firefox");
    assert_eq!(node.role, Role::Button);
    assert_eq!(
      node.description,
      "running, 2 windows, 3 notifications, pinned"
    );
    assert_eq!(
      announcement(&node),
      "Firefox, running, 2 windows, 3 notifications, pinned"
    );
  }

  #[test]
  fn idle_unpinned_item() {
    let node = item_node("Terminal", false, false, 0, 0, false);
    assert_eq!(node.description, "not running");
    assert!(!node.state.running);
    assert!(!node.state.pinned);
  }

  #[test]
  fn focused_item_says_focused() {
    let node = item_node("Mail", false, true, 1, 1, true);
    assert_eq!(node.description, "focused, running, 1 notifications");
  }
}
