//! dockyrs binary entrypoint: wiring, startup, and initial state loading.

use dock_backends::mock::MockBackend;
use dock_core::config::Config;
use dock_core::message::Message;
use dock_core::state::AppState;
use dock_platform::Platform;

fn main() {
  init_logging();

  // TODO(E-2): resolve OS config paths and load the user config.
  let config = Config::default();
  let mut state = AppState::new(config);

  // TODO(P-1): select the native backend via `dock_backends::current()`.
  // The mock keeps the skeleton runnable until a native backend lands.
  let backend = MockBackend::new();

  load_initial_state(&backend, &mut state);
  let entries = dock_ui::build_entries(&state);
  tracing::info!("dock ready with {} entries", entries.len());
}

fn init_logging() {
  // Placeholder until a structured subscriber is configured.
  tracing::info!("dockyrs starting");
}

fn load_initial_state(backend: &dyn Platform, state: &mut AppState) {
  if let Ok(apps) = backend.list_apps() {
    state.update(Message::SetApps(apps));
  }
  if let Ok(windows) = backend.list_windows() {
    state.update(Message::SetWindows(windows));
  }
  if let Ok(ws) = backend.workspaces() {
    state.update(Message::SetWorkspaces {
      current: ws.current,
      all: ws.all.into_iter().map(|w| w.id).collect(),
    });
  }
}
