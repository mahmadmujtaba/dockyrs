//! Drag-and-drop state machine for the dock (feature C-9).
//!
//! Dragging a dock item either:
//! - **reorders** pinned items (drop on another pinned slot), or
//! - **pins/unpins** an app (drop onto the "pin" / "unpin" drop zone, or drag
//!   an unpinned/running icon into the pinned section).
//!
//! The state machine is pure: it computes the drop target and the resulting
//! `Message` so the core can update and persist the order.

use crate::message::Message;

/// Where a dragged item would land if dropped now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget {
  /// Reorder the dragged pinned item to this index in the pinned list.
  PinnedSlot(usize),
  /// Drop onto the pinned area to pin a running/unpinned app.
  Pin,
  /// Drop onto the unpinned/"remove" area to unpin a pinned app.
  Unpin,
}

/// An in-progress drag (C-9).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DragState {
  /// The app id being dragged, and its current slot index.
  pub dragging: Option<DragItem>,
  /// Where dropping now would land (the drop-target feedback).
  pub target: Option<DropTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragItem {
  pub app: String,
  /// Index in the dock's current item list where the drag started.
  pub from: usize,
  /// Whether the item is currently pinned.
  pub pinned: bool,
}

impl DragState {
  pub fn new() -> Self {
    Self::default()
  }

  /// Whether a drag is currently in progress.
  pub fn is_dragging(&self) -> bool {
    self.dragging.is_some()
  }

  /// Begin dragging an item at `from`.
  pub fn start(&mut self, app: impl Into<String>, from: usize, pinned: bool) {
    self.dragging = Some(DragItem {
      app: app.into(),
      from,
      pinned,
    });
    self.target = None;
  }

  /// Update the drop target as the pointer moves over `index` in the dock,
  /// given the current number of pinned items. Dragging a pinned item over
  /// another pinned slot reorders; dragging an unpinned item over the pinned
  /// area proposes pinning; dragging a pinned item to the unpinned area
  /// proposes unpinning.
  pub fn hover(&mut self, index: usize, pinned_count: usize) {
    let Some(item) = &self.dragging else {
      return;
    };
    if index >= pinned_count {
      // Over the unpinned section.
      self.target = if item.pinned {
        Some(DropTarget::Unpin)
      } else {
        None
      };
      return;
    }
    self.target = if item.pinned {
      if index == item.from {
        None
      } else {
        Some(DropTarget::PinnedSlot(index))
      }
    } else {
      Some(DropTarget::Pin)
    };
  }

  /// Hover outside the drag-valid area (no drop target).
  pub fn hover_none(&mut self) {
    self.target = None;
  }

  /// Cancel the drag.
  pub fn cancel(&mut self) {
    self.dragging = None;
    self.target = None;
  }

  /// Finish the drag, returning the message that applies it (if any).
  ///
  /// The drag state is cleared regardless.
  pub fn drop_item(&mut self) -> Option<Message> {
    let item = self.dragging.take()?;
    let target = self.target.take();
    match target {
      Some(DropTarget::PinnedSlot(to)) => Some(Message::MovePinned { app: item.app, to }),
      Some(DropTarget::Pin) => Some(Message::PinApp(item.app)),
      Some(DropTarget::Unpin) => Some(Message::UnpinApp(item.app)),
      None => None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn drag_pinned_item_reorders() {
    let mut d = DragState::new();
    d.start("a", 0, true);
    assert!(d.is_dragging());
    d.hover(2, 3);
    assert_eq!(d.target, Some(DropTarget::PinnedSlot(2)));
    let msg = d.drop_item().unwrap();
    assert_eq!(
      msg,
      Message::MovePinned {
        app: "a".into(),
        to: 2
      }
    );
    assert!(!d.is_dragging());
    assert!(d.target.is_none());
  }

  #[test]
  fn drag_into_pinned_area_pins_unpinned_app() {
    let mut d = DragState::new();
    d.start("firefox", 4, false);
    d.hover(0, 3); // over the pinned section
    assert_eq!(d.target, Some(DropTarget::Pin));
    assert_eq!(d.drop_item().unwrap(), Message::PinApp("firefox".into()));
  }

  #[test]
  fn drag_pinned_out_of_section_unpins() {
    let mut d = DragState::new();
    d.start("a", 0, true);
    d.hover(4, 3); // over the unpinned section
    assert_eq!(d.target, Some(DropTarget::Unpin));
    assert_eq!(d.drop_item().unwrap(), Message::UnpinApp("a".into()));
  }

  #[test]
  fn dropping_on_own_slot_is_a_no_op() {
    let mut d = DragState::new();
    d.start("a", 1, true);
    d.hover(1, 3);
    assert_eq!(d.target, None);
    assert!(d.drop_item().is_none());
    assert!(!d.is_dragging());
  }

  #[test]
  fn leaving_the_dock_clears_the_target() {
    let mut d = DragState::new();
    d.start("a", 0, true);
    d.hover(2, 3);
    assert!(d.target.is_some());
    d.hover_none();
    assert_eq!(d.target, None);
    // Still dragging (just no valid drop target) until drop/cancel.
    assert!(d.is_dragging());
  }

  #[test]
  fn cancel_clears_the_drag() {
    let mut d = DragState::new();
    d.start("a", 0, true);
    d.hover(1, 3);
    d.cancel();
    assert!(!d.is_dragging());
    assert!(d.target.is_none());
    assert!(d.drop_item().is_none());
  }

  #[test]
  fn unpinned_item_over_unpinned_area_has_no_target() {
    let mut d = DragState::new();
    d.start("running", 3, false);
    d.hover(4, 2);
    assert_eq!(d.target, None);
    assert!(d.drop_item().is_none());
  }
}
