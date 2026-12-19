//! dockyrs binary entrypoint: wiring, startup, and initial state loading.

use dock_core::command::Command;
use dock_core::config::Config;
use dock_core::message::Message;
use dock_core::state::AppState;
use dock_platform::{Capability, Platform};
use std::time::Instant;

fn main() {
  init_logging();
  let args: Vec<String> = std::env::args().collect();

  // TODO(E-2): resolve OS config paths and load the user config.
  let config = Config::default();
  let mut state = AppState::new(config);

  // Use the native backend when its feature is enabled, otherwise fall back
  // to the mock so the skeleton stays runnable on any platform.
  let backend = select_backend();
  tracing::info!(capabilities = ?backend.capabilities(), "backend ready");

  if args.iter().any(|a| a == "--inspect") {
    inspect_backend(backend.as_ref());
    return;
  }

  load_initial_state(backend.as_ref(), &mut state);
  tracing::info!(apps = state.apps.len(), "discovered apps");

  if let Some(pos) = args.iter().position(|a| a == "--launcher") {
    let query = args.get(pos + 1).map(String::as_str).unwrap_or("");
    print_launcher(&state, query);
    return;
  }

  if let Some(pos) = args.iter().position(|a| a == "--launch") {
    let Some(query) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --launch <app id or name>");
      std::process::exit(2);
    };
    run_launch(backend.as_ref(), &mut state, query);
    return;
  }

  let entries = dock_ui::build_entries(&state);
  tracing::info!(entries = entries.len(), "dock ready");
}

/// Print the launcher entries matching `query` (C-1).
fn print_launcher(state: &AppState, query: &str) {
  let entries = dock_ui::launcher_entries(state, query);
  println!("{} apps", entries.len());
  for e in entries {
    println!("  - {} ({})", e.name, e.id);
  }
}

/// Resolve a query to an app id, launch it, and report whether the launch met
/// the C-1 500ms budget.
fn run_launch(backend: &dyn Platform, state: &mut AppState, query: &str) {
  // Exact id wins, then a unique name match from the launcher.
  let mut target = state
    .apps
    .iter()
    .find(|a| a.id == query)
    .map(|a| a.id.clone());
  if target.is_none() {
    let matches = dock_ui::launcher_entries(state, query);
    if matches.len() == 1 {
      target = Some(matches[0].id.clone());
    } else if matches.is_empty() {
      eprintln!("no app matching {query:?}");
      std::process::exit(1);
    } else {
      eprintln!("ambiguous query {query:?}; matches: {}", matches.len());
      for m in matches {
        eprintln!("  - {} ({})", m.name, m.id);
      }
      std::process::exit(1);
    }
  }
  let app_id = target.unwrap();

  // Drive the launch through the core: Message -> Command -> Platform.
  let commands = state.update(Message::LaunchApp(app_id.clone()));
  let start = Instant::now();
  let mut result = Ok(());
  for cmd in commands {
    result = dispatch(backend, cmd);
    if result.is_err() {
      break;
    }
  }
  let elapsed_ms = start.elapsed().as_millis() as u64;
  let ok = result.is_ok();
  state.update(Message::LaunchFinished {
    app: app_id.clone(),
    ok,
    elapsed_ms,
  });

  match result {
    Ok(()) => {
      let within = elapsed_ms < 500;
      println!(
        "launched {app_id} in {elapsed_ms}ms ({})",
        if within {
          "within C-1 budget"
        } else {
          "OVER C-1 budget"
        }
      );
      if !within {
        std::process::exit(1);
      }
    }
    Err(e) => {
      eprintln!("launch failed: {e}");
      std::process::exit(1);
    }
  }
}

/// Execute a core command against the platform backend.
fn dispatch(backend: &dyn Platform, cmd: Command) -> Result<(), String> {
  match cmd {
    Command::Launch(id) => backend.launch(&id).map_err(|e| e.to_string()),
    Command::FocusWindow(id) => backend.focus_window(id).map_err(|e| e.to_string()),
    Command::MinimizeWindow(id) => backend.minimize_window(id).map_err(|e| e.to_string()),
    Command::QuitApp(id) => backend.quit_app(&id).map_err(|e| e.to_string()),
    Command::SwitchWorkspace(id) => backend.switch_workspace(id).map_err(|e| e.to_string()),
  }
}

fn init_logging() {
  let _ = tracing_subscriber::fmt()
    .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
    .try_init();
}

/// Print a human-readable report of what the backend reports on this session.
fn inspect_backend(backend: &dyn Platform) {
  println!("== capabilities ==");
  let caps = backend.capabilities();
  for cap in [
    Capability::Events,
    Capability::WindowControl,
    Capability::Workspaces,
    Capability::Tray,
    Capability::Hotkeys,
  ] {
    let mark = if caps.contains(&cap) { "yes" } else { "no" };
    println!("  {cap:?}: {mark}");
  }

  println!("== apps ==");
  match backend.list_apps() {
    Ok(apps) => {
      println!("  {} apps", apps.len());
      for a in apps.iter().take(10) {
        println!("  - {} ({})", a.name, a.id);
      }
    }
    Err(e) => println!("  unsupported: {e}"),
  }

  println!("== windows ==");
  match backend.list_windows() {
    Ok(windows) => {
      println!("  {} windows", windows.len());
      for w in windows.iter().take(15) {
        println!(
          "  - [{}{}] {} — {}",
          w.id,
          if w.focused { " focused" } else { "" },
          if w.minimized { "min " } else { "" },
          w.title
        );
      }
    }
    Err(e) => println!("  unsupported: {e}"),
  }

  println!("== workspaces ==");
  match backend.workspaces() {
    Ok(ws) => {
      println!("  current: {}", ws.current);
      for w in &ws.all {
        println!("  - {} ({})", w.name, w.id);
      }
    }
    Err(e) => println!("  unsupported: {e}"),
  }

  println!("== tray ==");
  match backend.tray_items() {
    Ok(items) => {
      println!("  {} items", items.len());
      for it in items {
        println!("  - {} ({})", it.title, it.id);
      }
    }
    Err(e) => println!("  unsupported: {e}"),
  }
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
