//! iced dock view (features C-3, C-7): renders dock entries with a running
//! indicator dot and a window-count badge.

use crate::DockEntryView;
use dock_core::preview::{HoverState, Preview};
use iced::widget::{button, column, container, image, row, text};
use iced::{Alignment, Element, Length};

/// Whether previews for the hovered app should be shown now (C-6).
pub fn previews_visible(hover: &HoverState) -> bool {
  hover.previews_due()
}

/// Whether a window list should be shown for an app (C-7).
///
/// The list is shown for a multi-window app that is currently exposed.
pub fn window_list_visible(window_count: usize, exposed: bool) -> bool {
  exposed && window_count > 1
}

/// Render the exposed window list for an app (C-7): one row per window with
/// a click to focus and a control to minimize it.
pub fn view_window_list<'a, M: 'static + Clone>(
  windows: &'a [(dock_platform::WindowId, String)],
  on_focus: impl Fn(dock_platform::WindowId) -> M + 'a,
  on_minimize: impl Fn(dock_platform::WindowId) -> M + 'a,
) -> Element<'a, M> {
  let mut items = column![].spacing(4).padding(8);
  for (id, title) in windows {
    let focus = button(text(title).size(12))
      .width(Length::Fill)
      .on_press(on_focus(*id));
    let minimize = button(text("–").size(12))
      .padding(2)
      .on_press(on_minimize(*id));
    items = items.push(row![focus, minimize].spacing(4).align_y(Alignment::Center));
  }
  container(items).padding(4).into()
}

/// Render an explicit list of previews with focus/minimize controls (C-6).
///
/// `on_focus`/`on_minimize` build the messages for each preview's actions.
pub fn view_preview_list<'a, M: 'static + Clone>(
  previews: &'a [Preview],
  on_focus: impl Fn(dock_platform::WindowId) -> M + 'a,
  on_minimize: impl Fn(dock_platform::WindowId) -> M + 'a,
) -> Element<'a, M> {
  let mut items = row![].spacing(8);
  for preview in previews {
    let mut card = column![].spacing(2).align_x(Alignment::Center);
    // Thumbnail image when capture succeeded (C-6).
    if let Some(thumb) = &preview.thumbnail {
      let handle = image::Handle::from_rgba(thumb.width, thumb.height, thumb.rgba.clone());
      card = card.push(image(handle).width(Length::Fixed(160.0)));
    }

    let title = text(&preview.title).size(11);
    let focus = button(title).on_press(on_focus(preview.window));
    let minimize = button(text("–").size(11))
      .padding(2)
      .on_press(on_minimize(preview.window));
    items = items.push(
      column![card, focus, minimize]
        .spacing(2)
        .align_x(Alignment::Center),
    );
  }
  container(items).padding(8).into()
}

/// Whether an entry should show a running indicator (C-3).
pub fn shows_running_indicator(entry: &DockEntryView) -> bool {
  entry.running
}

/// Whether the dock should render its entries, given auto-hide visibility (C-4).
pub fn is_dock_visible(visible: bool) -> bool {
  visible
}

/// Render an app context menu (S-1): one button per menu item.
///
/// `on_action` builds the message for a chosen item's action.
pub fn view_context_menu<'a, M: 'static + Clone>(
  items: &'a [dock_core::menu::MenuItem],
  on_action: impl Fn(dock_core::menu::MenuAction) -> M + 'a,
) -> Element<'a, M> {
  let mut col = column![].spacing(2).padding(4);
  for item in items {
    col = col.push(
      button(text(&item.label).size(12))
        .width(Length::Fill)
        .padding(4)
        .on_press(on_action(item.action)),
    );
  }
  container(col).padding(4).into()
}

/// Render the app switcher overlay (N-3): the highlighted entry is emphasized.
///
/// `on_confirm` is emitted for the highlighted entry when clicked.
pub fn view_app_switcher<'a, M: 'static + Clone>(
  entries: &'a [dock_core::switcher::SwitcherEntry],
  selected: usize,
  on_confirm: impl Fn(dock_platform::WindowId) -> M + 'a,
) -> Element<'a, M> {
  let mut col = column![].spacing(4).padding(8);
  for (i, entry) in entries.iter().enumerate() {
    let label = format!("{} — {}", entry.app, entry.title);
    let text_widget = if i == selected {
      text(label).size(13)
    } else {
      text(label).size(11)
    };
    col = col.push(
      button(text_widget)
        .width(Length::Fill)
        .padding(4)
        .on_press(on_confirm(entry.window)),
    );
  }
  container(col).padding(6).into()
}

/// Render a minimize/unminimize animation as a scaled box (N-4): the box
/// shrinks toward the dock when minimizing (progress 0→1) and grows when
/// restoring. Returns the box size for the given animation progress.
pub fn minimize_box_size(progress: f64, full: f32, rest: f32) -> f32 {
  let p = progress.clamp(0.0, 1.0) as f32;
  full + (rest - full) * p
}

/// Render the workspace switcher (N-1): one button per workspace, with the
/// current workspace highlighted. Clicking emits `on_select(id)`.
pub fn view_workspace_switcher<'a, M: 'static + Clone>(
  workspaces: &'a [crate::WorkspaceEntryView],
  on_select: impl Fn(u64) -> M + 'a,
) -> Element<'a, M> {
  let mut bar = row![].spacing(4);
  for ws in workspaces {
    let label = if ws.current {
      format!("[{}]", ws.name)
    } else {
      ws.name.clone()
    };
    bar = bar.push(
      button(text(label).size(11))
        .padding(4)
        .on_press(on_select(ws.id)),
    );
  }
  container(bar).padding(4).into()
}

/// Drop-target feedback for the dock: which slot the dragged item will land in
/// (C-9). Returns the index of the highlighted slot, if any.
pub fn drop_indicator_index(target: Option<dock_core::drag::DropTarget>) -> Option<usize> {
  use dock_core::drag::DropTarget;
  match target {
    Some(DropTarget::PinnedSlot(i)) => Some(i),
    Some(DropTarget::Pin) | Some(DropTarget::Unpin) | None => None,
  }
}

/// Whether the dock should show "pin" drop feedback (C-9).
pub fn shows_pin_target(target: Option<dock_core::drag::DropTarget>) -> bool {
  matches!(
    target,
    Some(dock_core::drag::DropTarget::Pin | dock_core::drag::DropTarget::Unpin)
  )
}

/// Render the dock entries with hover magnification (C-8).
///
/// Each entry is sized by `dock_core::animation::magnify_sizes` given the
/// hovered index, so the hovered icon grows and neighbours taper.
pub fn view_dock_magnified<M: 'static>(
  entries: &[DockEntryView],
  visible: bool,
  hovered: Option<usize>,
  cfg: dock_core::animation::MagnifyConfig,
  amount: f64,
) -> Element<'_, M> {
  if !is_dock_visible(visible) {
    return row![].into();
  }
  let sizes = dock_core::animation::magnify_sizes_with_amount(entries.len(), hovered, cfg, amount);
  let mut row_widgets = row![].spacing(12).align_y(Alignment::End);
  for (i, entry) in entries.iter().enumerate() {
    let size = sizes.get(i).copied().unwrap_or(cfg.base_size);
    let mut item = column![].spacing(2).align_x(Alignment::Center);
    item = item.push(text(&entry.name).size((size * 0.25).max(8.0) as f32));
    if shows_running_indicator(entry) {
      item = item.push(text("•").size(12));
    }
    if entry.window_count > 1 {
      item = item.push(container(text(entry.window_count.to_string()).size(10)).padding(1));
    }
    row_widgets = row_widgets.push(
      container(item)
        .width(Length::Fixed(size as f32))
        .height(Length::Fixed(size as f32)),
    );
  }
  container(row_widgets)
    .width(Length::Shrink)
    .padding(8)
    .into()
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
      icon_path: None,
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

  #[test]
  fn minimize_box_shrinks_and_grows() {
    // Minimize: progress 0 -> full size, progress 1 -> rest (small).
    assert_eq!(minimize_box_size(0.0, 200.0, 40.0), 200.0);
    assert_eq!(minimize_box_size(1.0, 200.0, 40.0), 40.0);
    let mid = minimize_box_size(0.5, 200.0, 40.0);
    assert!(mid > 40.0 && mid < 200.0);
  }

  #[test]
  fn drop_indicator_points_at_target_slot() {
    use dock_core::drag::DropTarget;
    assert_eq!(
      drop_indicator_index(Some(DropTarget::PinnedSlot(2))),
      Some(2)
    );
    assert_eq!(drop_indicator_index(Some(DropTarget::Pin)), None);
    assert!(shows_pin_target(Some(DropTarget::Pin)));
    assert!(shows_pin_target(Some(DropTarget::Unpin)));
    assert!(!shows_pin_target(Some(DropTarget::PinnedSlot(0))));
    assert!(!shows_pin_target(None));
  }

  #[test]
  fn window_list_only_for_multi_window_exposed_apps() {
    assert!(window_list_visible(3, true));
    assert!(!window_list_visible(3, false));
    assert!(!window_list_visible(1, true));
  }

  #[test]
  fn previews_visible_within_budget() {
    let mut hover = HoverState::default();
    assert!(!previews_visible(&hover));
    hover.hover(Some("a".into()));
    assert!(!previews_visible(&hover));
    hover.advance(250);
    assert!(previews_visible(&hover));
  }
}
