//! Keyboard navigation model for the dock (feature A-1).
//!
//! Key semantics (documented shortcuts):
//! - `Left` / `Right`: move focus between dock items (wraps).
//! - `Home` / `End`: jump to the first / last item.
//! - `Enter` / `Space`: activate the focused item.
//! - `ContextMenu` (or `Shift+F10`): open the focused item's context menu.
//! - `Escape`: close any open menu/overlay.

/// A key the dock reacts to (A-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
  Left,
  Right,
  Home,
  End,
  Enter,
  Space,
  ContextMenu,
  Escape,
}

/// What a key press asks the host to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
  /// Move the focus to another dock item.
  Focus(usize),
  /// Activate the focused item (launch/focus/switch).
  Activate(usize),
  /// Open the context menu for the focused item.
  OpenMenu(usize),
  /// Close the current overlay/menu.
  Dismiss,
  /// Nothing to do.
  None,
}

/// Keyboard focus over the dock's item list.
#[derive(Debug, Clone, Default)]
pub struct KeyboardNav {
  /// Index of the focused item, if any.
  pub focus: Option<usize>,
}

impl KeyboardNav {
  pub fn new() -> Self {
    Self::default()
  }

  /// Handle a key press given the current item count.
  pub fn handle(&mut self, key: Key, count: usize) -> KeyAction {
    if count == 0 {
      return KeyAction::None;
    }
    // With no focus yet, a directional key focuses the first item rather than
    // skipping past it (A-1).
    if self.focus.is_none() && matches!(key, Key::Left | Key::Right) {
      self.focus = Some(0);
      return KeyAction::Focus(0);
    }
    let current = self.focus.unwrap_or(0).min(count - 1);
    match key {
      Key::Left => {
        let next = if current == 0 { count - 1 } else { current - 1 };
        self.focus = Some(next);
        KeyAction::Focus(next)
      }
      Key::Right => {
        let next = (current + 1) % count;
        self.focus = Some(next);
        KeyAction::Focus(next)
      }
      Key::Home => {
        self.focus = Some(0);
        KeyAction::Focus(0)
      }
      Key::End => {
        self.focus = Some(count - 1);
        KeyAction::Focus(count - 1)
      }
      Key::Enter | Key::Space => {
        self.focus = Some(current);
        KeyAction::Activate(current)
      }
      Key::ContextMenu => {
        self.focus = Some(current);
        KeyAction::OpenMenu(current)
      }
      Key::Escape => {
        self.focus = None;
        KeyAction::Dismiss
      }
    }
  }

  /// The focused index, clamped to the item count.
  pub fn focused(&self, count: usize) -> Option<usize> {
    self.focus.filter(|i| *i < count)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn arrow_keys_move_and_wrap_focus() {
    let mut nav = KeyboardNav::new();
    assert_eq!(nav.handle(Key::Right, 3), KeyAction::Focus(0));
    assert_eq!(nav.handle(Key::Right, 3), KeyAction::Focus(1));
    assert_eq!(nav.handle(Key::Left, 3), KeyAction::Focus(0));
    assert_eq!(nav.handle(Key::Left, 3), KeyAction::Focus(2));
  }

  #[test]
  fn home_end_enter_space_context_escape() {
    let mut nav = KeyboardNav::new();
    assert_eq!(nav.handle(Key::End, 4), KeyAction::Focus(3));
    assert_eq!(nav.handle(Key::Home, 4), KeyAction::Focus(0));
    assert_eq!(nav.handle(Key::Enter, 4), KeyAction::Activate(0));
    assert_eq!(nav.handle(Key::Space, 4), KeyAction::Activate(0));
    assert_eq!(nav.handle(Key::ContextMenu, 4), KeyAction::OpenMenu(0));
    assert_eq!(nav.handle(Key::Escape, 4), KeyAction::Dismiss);
    assert_eq!(nav.focus, None);
  }

  #[test]
  fn empty_dock_does_nothing() {
    let mut nav = KeyboardNav::new();
    assert_eq!(nav.handle(Key::Right, 0), KeyAction::None);
    assert_eq!(nav.handle(Key::Enter, 0), KeyAction::None);
  }
}
