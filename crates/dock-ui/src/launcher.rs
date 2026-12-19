//! iced launcher UI (feature C-1): a searchable list of installed apps.
//!
//! The launcher derives its entries from `dock-core`'s `AppState`; selecting an
//! entry yields the selected app id so the host can launch it.

use dock_core::command::Command;
use dock_core::message::Message;
use dock_core::state::AppState;
use iced::widget::{button, column, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Task};

use crate::{launcher_entries, LauncherEntryView};

/// Events produced by the launcher UI.
#[derive(Debug, Clone)]
pub enum LauncherMessage {
  QueryChanged(String),
  AppSelected(String),
  /// Toggle pin state for an app (C-2).
  PinToggled(String),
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

  /// Apply a UI message. Returns the id of an app to launch (if one was
  /// selected) and the state changes that should be persisted.
  pub fn update(
    &mut self,
    message: LauncherMessage,
  ) -> (Task<LauncherMessage>, Option<String>, Vec<Command>) {
    match message {
      LauncherMessage::QueryChanged(q) => {
        self.query = q;
        (Task::none(), None, Vec::new())
      }
      LauncherMessage::AppSelected(id) => (Task::none(), Some(id), Vec::new()),
      LauncherMessage::PinToggled(id) => {
        let msg = if self.state.pinned.contains(&id) {
          Message::UnpinApp(id)
        } else {
          Message::PinApp(id)
        };
        let commands = self.state.update(msg);
        (Task::none(), None, commands)
      }
    }
  }

  /// Whether an app is currently pinned.
  pub fn is_pinned(&self, id: &str) -> bool {
    self.state.pinned.iter().any(|p| p == id)
  }

  pub fn view(&self) -> Element<'_, LauncherMessage> {
    let input = text_input("Search apps…", &self.query)
      .on_input(LauncherMessage::QueryChanged)
      .padding(8);

    let mut list = column![].spacing(4).padding(8);
    for entry in self.filtered() {
      let name = entry.name.clone();
      let id = entry.id.clone();
      let pinned = self.is_pinned(&id);
      let pin_icon = if pinned { "★" } else { "☆" };
      let pin_msg = LauncherMessage::PinToggled(id.clone());
      let label = row![
        text(name).width(Length::Fill),
        text(id.clone()).size(12),
        button(text(pin_icon)).padding(4).on_press(pin_msg),
      ]
      .align_y(Alignment::Center)
      .spacing(8);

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

#[cfg(test)]
mod tests {
  use super::*;
  use dock_platform::AppInfo;

  fn state_with_apps() -> AppState {
    let mut state = AppState::new(dock_core::config::Config::default());
    state.update(Message::SetApps(vec![
      AppInfo {
        id: "terminal".into(),
        name: "Terminal".into(),
        icon: None,
      },
      AppInfo {
        id: "firefox".into(),
        name: "Firefox".into(),
        icon: None,
      },
    ]));
    state
  }

  #[test]
  fn pin_toggle_pins_unpins_and_persists() {
    let mut launcher = Launcher::new(state_with_apps());
    assert!(!launcher.is_pinned("terminal"));

    // Pin via UI message -> state updated and a SaveConfig command emitted.
    let (_, selected, cmds) = launcher.update(LauncherMessage::PinToggled("terminal".into()));
    assert!(selected.is_none());
    assert!(launcher.is_pinned("terminal"));
    assert!(cmds
      .iter()
      .any(|c| matches!(c, Command::SaveConfig(cfg) if cfg.dock.pinned_apps == vec!["terminal"])));

    // Toggling again unpins and saves.
    let (_, _, cmds) = launcher.update(LauncherMessage::PinToggled("terminal".into()));
    assert!(!launcher.is_pinned("terminal"));
    assert!(cmds
      .iter()
      .any(|c| matches!(c, Command::SaveConfig(cfg) if cfg.dock.pinned_apps.is_empty())));
  }

  #[test]
  fn query_and_selection_still_work() {
    let mut launcher = Launcher::new(state_with_apps());
    let (_, selected, cmds) = launcher.update(LauncherMessage::QueryChanged("fire".into()));
    assert!(selected.is_none());
    assert!(cmds.is_empty());
    assert_eq!(launcher.filtered().len(), 1);
    let (_, selected, _) = launcher.update(LauncherMessage::AppSelected("firefox".into()));
    assert_eq!(selected.as_deref(), Some("firefox"));
  }
}
