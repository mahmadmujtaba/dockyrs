//! iced dock view (features C-3, C-7): renders dock entries with a running
//! indicator dot and a window-count badge.

use crate::DockEntryView;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};

/// Whether an entry should show a running indicator (C-3).
pub fn shows_running_indicator(entry: &DockEntryView) -> bool {
  entry.running
}

/// Whether the dock should render its entries, given auto-hide visibility (C-4).
pub fn is_dock_visible(visible: bool) -> bool {
  visible
}

/// Render the dock entries into an iced element (horizontal row).
///
/// When `visible` is false (auto-hidden), nothing is rendered. Generic over the
/// message type because the dock view does not emit messages.
pub fn view_dock<M: 'static>(entries: &[DockEntryView], visible: bool) -> Element<'_, M> {
  if !is_dock_visible(visible) {
    return row![].into();
  }
  let mut row_widgets = row![].spacing(12).align_y(Alignment::End);

  for entry in entries {
    let icon = text(&entry.name).size(12);
    let mut item = column![].spacing(2).align_x(Alignment::Center);

    item = item.push(icon);

    // Running indicator dot (C-3): shown for running apps.
    if shows_running_indicator(entry) {
      item = item.push(text("•").size(12));
    }

    // Window-count badge (C-7).
    if entry.window_count > 1 {
      item = item.push(container(text(entry.window_count.to_string()).size(10)).padding(1));
    }
    // Notification badge (S-3).
    if entry.badge > 0 {
      item = item.push(text(entry.badge.to_string()).size(10));
    }

    row_widgets = row_widgets.push(
      container(item)
        .width(Length::Fixed(64.0))
        .height(Length::Fixed(64.0)),
    );
  }

  container(row_widgets)
    .width(Length::Shrink)
    .padding(8)
    .into()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn entry(running: bool, window_count: usize) -> DockEntryView {
    DockEntryView {
      id: "a".into(),
      name: "A".into(),
      icon: None,
      pinned: false,
      running,
      window_count,
      badge: 0,
    }
  }

  #[test]
  fn indicator_shown_only_when_running() {
    assert!(shows_running_indicator(&entry(true, 1)));
    assert!(!shows_running_indicator(&entry(false, 0)));
  }

  #[test]
  fn visibility_flag_controls_rendering() {
    assert!(is_dock_visible(true));
    assert!(!is_dock_visible(false));
  }
}
