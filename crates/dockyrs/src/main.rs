//! dockyrs binary entrypoint: wiring, startup, and initial state loading.

use dock_core::config::Config;
use dock_core::message::Message;
use dock_core::state::AppState;
use dock_platform::Platform;

fn main() {
  init_logging();

  // TODO(E-2): resolve OS config paths and load the user config.
  let config = Config::default();
  let mut state = AppState::new(config);

  // Use the native backend when its feature is enabled, otherwise fall back
  // to the mock so the skeleton stays runnable on any platform.
  let backend = select_backend();
  tracing::info!(capabilities = ?backend.capabilities(), "backend ready");

  load_initial_state(backend.as_ref(), &mut state);
  tracing::info!(apps = state.apps.len(), "discovered apps");
  let entries = dock_ui::build_entries(&state);
  tracing::info!(entries = entries.len(), "dock ready");
}

fn init_logging() {
  // Placeholder until a structured subscriber is configured.
  tracing::info!("dockyrs starting");
}

/// Build the platform backend.
///
/// With a backend feature enabled, use the native selector (which reports an
/// explicit `Unsupported` error for sessions missing required protocols, per
/// P-5). Without one, use the in-memory mock for development.
fn select_backend() -> Box<dyn Platform> {
  #[cfg(any(
    feature = "linux-wayland",
    feature = "linux-x11",
    feature = "macos",
    feature = "windows"
  ))]
  {
    match dock_backends::current() {
      Ok(backend) => backend,
      Err(err) => {
        eprintln!("dockyrs: cannot start: {err}");
        std::process::exit(1);
      }
    }
  }

  #[cfg(not(any(
    feature = "linux-wayland",
    feature = "linux-x11",
    feature = "macos",
    feature = "windows"
  )))]
  {
    tracing::warn!("no backend feature enabled; using mock backend");
    Box::new(dock_backends::mock::MockBackend::new())
  }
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
