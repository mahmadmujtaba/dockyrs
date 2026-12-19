//! The real dock application window: a borderless, transparent, always-on-top
//! window pinned to the screen edge, rendering real app icons with hover
//! magnification and click-to-launch/focus.

use crate::{build_entries, DockEntryView};
use dock_core::config::Config;
use dock_core::layout::{Corner, Edge, Position};
use dock_core::state::AppState;
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Task};

/// Messages handled by the dock window.
#[derive(Debug, Clone)]
pub enum DockAppMessage {
  /// Hover an item (Some index) or leave (None) (C-8).
  Hover(Option<usize>),
  /// Click an item -> launch/focus (C-1/N-2).
  Activate(usize),
  /// Advance animations by delta ms (C-8).
  Tick(f64),
}

/// The dock window application state.
pub struct DockApp {
  entries: Vec<DockEntryView>,
  hovered: Option<usize>,
  magnify: dock_core::animation::MagnifyConfig,
  magnify_amount: dock_core::animation::Animation,
  /// The platform backend, used to launch/focus/quit apps.
  platform: Box<dyn dock_platform::Platform>,
}

impl DockApp {
  pub fn new(state: AppState, platform: Box<dyn dock_platform::Platform>) -> Self {
    Self {
      entries: build_entries(&state),
      hovered: None,
      magnify: dock_core::animation::MagnifyConfig::default(),
      magnify_amount: dock_core::animation::Animation::new(0.0, 150.0),
      platform,
    }
  }

  pub fn update(&mut self, msg: DockAppMessage) -> Task<DockAppMessage> {
    match msg {
      DockAppMessage::Hover(index) => {
        self.hovered = index;
        self
          .magnify_amount
          .set_target(if index.is_some() { 1.0 } else { 0.0 });
      }
      DockAppMessage::Tick(delta) => {
        self.magnify_amount.advance(delta);
      }
      DockAppMessage::Activate(index) => {
        if let Some(entry) = self.entries.get(index) {
          let id = entry.id.clone();
          // Running app: focus its window; otherwise launch it.
          if entry.running {
            if let Ok(windows) = self.platform.list_windows() {
              if let Some(w) = windows.into_iter().find(|w| w.app == id) {
                let _ = self.platform.focus_window(w.id);
              }
            }
          } else {
            let _ = self.platform.launch(&id);
          }
        }
      }
    }
    Task::none()
  }

  pub fn view(&self) -> Element<'_, DockAppMessage> {
    use iced::widget::mouse_area;
    // A transparent row of icon tiles, each hoverable and clickable.
    let mut items = row![].spacing(10).align_y(Alignment::End).padding(6);
    let sizes = dock_core::animation::magnify_sizes_with_amount(
      self.entries.len(),
      self.hovered,
      self.magnify,
      self.magnify_amount.value,
    );
    for (i, entry) in self.entries.iter().enumerate() {
      let size = sizes.get(i).copied().unwrap_or(self.magnify.base_size) as f32;
      let icon: Element<'_, DockAppMessage> = match &entry.icon_path {
        Some(path) if path.is_file() => {
          iced::widget::image(iced::widget::image::Handle::from_path(path.clone()))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .into()
        }
        _ => {
          let initial = entry.name.chars().next().unwrap_or('?').to_string();
          container(iced::widget::text(initial).size(size * 0.5))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .center_x(Length::Fixed(size))
            .center_y(Length::Fixed(size))
            .into()
        }
      };
      let indicator: Element<'_, DockAppMessage> = if entry.running {
        iced::widget::text("•").size(10).into()
      } else {
        iced::widget::text(" ").size(10).into()
      };
      let tile = column![icon, indicator]
        .spacing(1)
        .align_x(Alignment::Center);
      let clickable = mouse_area(tile)
        .on_press(DockAppMessage::Activate(i))
        .on_enter(DockAppMessage::Hover(Some(i)))
        .on_exit(DockAppMessage::Hover(None));
      items = items.push(clickable);
    }
    container(items)
      .width(Length::Shrink)
      .padding(8)
      .center_x(Length::Fill)
      .into()
  }
}

/// Window settings for the dock overlay: transparent, borderless, always on
/// top, non-resizable, positioned at the configured screen edge.
pub fn dock_window_settings(config: &Config) -> iced::window::Settings {
  use iced::window::settings::Settings;
  use iced::window::{Level, Position as WinPos};
  let dock_pos = dock_core::layout::position_from_config(config);
  let pos_fn: fn(iced::Size, iced::Size) -> iced::Point = match dock_pos {
    Position::Edge(Edge::Bottom)
    | Position::Corner(Corner::BottomLeft)
    | Position::Corner(Corner::BottomRight) => |screen, window| {
      iced::Point::new(
        (screen.width - window.width) / 2.0,
        screen.height - window.height,
      )
    },
    Position::Edge(Edge::Top) => {
      |screen, window| iced::Point::new((screen.width - window.width) / 2.0, 0.0)
    }
    _ => |screen, window| {
      iced::Point::new(
        (screen.width - window.width) / 2.0,
        screen.height - window.height,
      )
    },
  };
  Settings {
    size: iced::Size::new(600.0, 110.0),
    resizable: false,
    decorations: false,
    transparent: true,
    level: Level::AlwaysOnTop,
    position: WinPos::SpecificWith(pos_fn),
    ..Default::default()
  }
}
