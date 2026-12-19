//! iced launcher UI (feature C-1): a searchable list of installed apps.
//!
//! The launcher derives its entries from `dock-core`'s `AppState`; selecting an
//! entry yields the selected app id so the host can launch it.

use dock_core::state::AppState;
use iced::widget::{button, column, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Task};

use crate::{launcher_entries, LauncherEntryView};

/// Events produced by the launcher UI.
#[derive(Debug, Clone)]
pub enum LauncherMessage {
  QueryChanged(String),
  AppSelected(String),
}

/// The launcher view state.
pub struct Launcher {
  state: AppState,
  query: String,
}

impl Launcher {
  pub fn new(state: AppState) -> Self {
    Self {
      state,
      query: String::new(),
    }
  }

  fn filtered(&self) -> Vec<LauncherEntryView> {
    launcher_entries(&self.state, &self.query)
  }

  /// Apply a UI message. Returns the id of an app to launch, if one was
  /// selected.
  pub fn update(&mut self, message: LauncherMessage) -> (Task<LauncherMessage>, Option<String>) {
    match message {
      LauncherMessage::QueryChanged(q) => {
        self.query = q;
        (Task::none(), None)
      }
      LauncherMessage::AppSelected(id) => (Task::none(), Some(id)),
    }
  }

  pub fn view(&self) -> Element<'_, LauncherMessage> {
    let input = text_input("Search apps…", &self.query)
      .on_input(LauncherMessage::QueryChanged)
      .padding(8);

    let mut list = column![].spacing(4).padding(8);
    for entry in self.filtered() {
      let name = entry.name.clone();
      let id = entry.id.clone();
      let label =
        row![text(name).width(Length::Fill), text(id.clone()).size(12)].align_y(Alignment::Center);

      list = list.push(
        button(label)
          .width(Length::Fill)
          .padding(6)
          .on_press(LauncherMessage::AppSelected(id)),
      );
    }

    column![input, scrollable(list).height(Length::Fill)]
      .spacing(8)
      .padding(8)
      .into()
  }
}
