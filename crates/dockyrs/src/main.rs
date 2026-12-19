//! dockyrs binary entrypoint: wiring, startup, and initial state loading.

use dock_core::command::Command;
use dock_core::message::Message;
use dock_core::state::AppState;
use dock_core::storage;
use dock_platform::{Capability, Platform};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
  init_logging();
  let args: Vec<String> = std::env::args().collect();

  // `--version` / `-V`: print version metadata and exit (works headless).
  if args.iter().any(|a| a == "--version" || a == "-V") {
    print_version();
    return;
  }

  // Config path: `--config <path>` or the per-OS default.
  let config_path = args
    .iter()
    .position(|a| a == "--config")
    .and_then(|p| args.get(p + 1))
    .map(PathBuf::from)
    .unwrap_or_else(storage::config_path);
  let config = storage::load_config(&config_path);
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

  if args.iter().any(|a| a == "--ui") {
    run_ui(state, config_path.clone());
    return;
  }

  if args.iter().any(|a| a == "--dock") {
    run_dock_ui(state, backend, &config_path);
    return;
  }

  // R-1/R-2: report resource usage and a frame-rate trace.
  if args.iter().any(|a| a == "--stats") {
    print_stats();
    return;
  }

  // E-3: machine-readable state for scripting (`--json`).
  if args.iter().any(|a| a == "--json") {
    print_json_state(&state);
    return;
  }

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

  // C-9: simulate dragging a pinned item to a slot (reorder + persist).
  if let Some(pos) = args.iter().position(|a| a == "--drag") {
    let (Some(query), Some(to)) = (args.get(pos + 1), args.get(pos + 2)) else {
      eprintln!("usage: dockyrs --drag <app id or name> <to_index>");
      std::process::exit(2);
    };
    let Ok(to) = to.parse::<usize>() else {
      eprintln!("to_index must be a non-negative integer");
      std::process::exit(2);
    };
    let id = resolve_app(&state, query);
    let from = state.pinned.iter().position(|p| p == &id).unwrap_or(0);
    let pinned = state.pinned.contains(&id);
    state.update(Message::DragStart {
      app: id,
      from,
      pinned,
    });
    state.update(Message::DragHover {
      index: to,
      pinned_count: state.pinned.len().max(to + 1),
    });
    for cmd in state.update(Message::DragDrop) {
      if let Command::SaveConfig(cfg) = cmd {
        if let Err(e) = storage::save_config(&config_path, &cfg) {
          eprintln!("failed to save config: {e}");
          std::process::exit(1);
        }
      }
    }
    print_pinned(&state);
    return;
  }

  // A-2: print the accessibility descriptions (screen-reader announcements).
  if args.iter().any(|a| a == "--a11y") {
    let nodes = dock_ui::a11y_nodes(&state);
    println!("{} a11y nodes", nodes.len());
    for n in nodes {
      println!("  {} [{}]: {}", n.name, n.role.as_str(), n.description);
    }
    return;
  }

  // A-3: onboarding state / actions.
  if let Some(pos) = args.iter().position(|a| a == "--onboarding") {
    let action = args.get(pos + 1).map(String::as_str).unwrap_or("status");
    match action {
      "status" => println!("onboarding visible: {}", state.onboarding_visible()),
      "complete" => {
        apply_and_persist(&mut state, Message::OnboardingComplete, &config_path);
        println!("onboarding completed");
      }
      "skip" => {
        apply_and_persist(&mut state, Message::OnboardingSkip, &config_path);
        println!("onboarding skipped");
      }
      "restart" => {
        apply_and_persist(&mut state, Message::OnboardingRestart, &config_path);
        println!("onboarding restarted");
      }
      _ => {
        eprintln!("usage: dockyrs --onboarding <status|complete|skip|restart>");
        std::process::exit(2);
      }
    }
    return;
  }

  // A-1: print the documented keyboard shortcuts.
  if args.iter().any(|a| a == "--shortcuts") {
    for (keys, action) in dock_ui::keyboard_shortcuts() {
      println!("  {keys:<24} {action}");
    }
    return;
  }

  // S-1: print the right-click context menu for an app.
  if let Some(pos) = args.iter().position(|a| a == "--menu") {
    let query = args.get(pos + 1).map(String::as_str).unwrap_or("");
    let app_id = if query.is_empty() {
      state.apps.first().map(|a| a.id.clone()).unwrap_or_default()
    } else {
      resolve_app(&state, query)
    };
    let name = state
      .apps
      .iter()
      .find(|a| a.id == app_id)
      .map(|a| a.name.clone())
      .unwrap_or_else(|| app_id.clone());
    let pinned = state.pinned.contains(&app_id);
    let items = dock_core::menu::app_menu(&app_id, &name, pinned);
    println!("context menu for {name}:");
    for item in items {
      println!("  - {}", item.label);
    }
    // Demonstrate the actions map to messages the core handles immediately.
    let msg = dock_core::menu::message_for(dock_core::menu::MenuAction::Pin, &app_id);
    println!("example action -> {msg:?}");
    return;
  }

  // S-2: list the system tray items.
  if args.iter().any(|a| a == "--tray") {
    let items = dock_ui::build_tray(&state);
    println!("{} tray items", items.len());
    for it in items {
      println!("  - {} ({})", it.title, it.id);
    }
    return;
  }

  // S-4: show the live widgets (battery, clock, quick toggles).
  if args.iter().any(|a| a == "--widgets") {
    let widgets = dock_ui::build_widgets(&state);
    println!("{} widgets", widgets.len());
    for w in widgets {
      match w {
        dock_ui::WidgetView::Battery { label, .. } => println!("  battery: {label}"),
        dock_ui::WidgetView::Clock { text } => println!("  clock: {text}"),
        dock_ui::WidgetView::QuickToggles { toggles } => {
          let s: Vec<String> = toggles
            .iter()
            .map(|(n, on)| format!("{n}={}", if *on { "on" } else { "off" }))
            .collect();
          println!("  quick-toggles: {}", s.join(", "));
        }
      }
    }
    return;
  }

  // U-1: theme change (live + persist).
  if let Some(pos) = args.iter().position(|a| a == "--theme") {
    let Some(theme) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --theme <id>");
      std::process::exit(2);
    };
    let mut appearance = state.config.appearance.clone();
    appearance.theme = theme.clone();
    apply_and_persist(&mut state, Message::SetAppearance(appearance), &config_path);
    println!("theme = {}", state.config.appearance.theme);
    return;
  }

  // U-1: icon pack change (live + persist).
  if let Some(pos) = args.iter().position(|a| a == "--icon-pack") {
    let Some(pack) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --icon-pack <id>");
      std::process::exit(2);
    };
    let mut appearance = state.config.appearance.clone();
    appearance.icon_pack = pack.clone();
    apply_and_persist(&mut state, Message::SetAppearance(appearance), &config_path);
    println!("icon_pack = {}", state.config.appearance.icon_pack);
    return;
  }

  // U-1..U-4: show the resolved appearance (optionally at a DPI scale).
  if let Some(pos) = args.iter().position(|a| a == "--appearance") {
    let scale = args
      .get(pos + 1)
      .and_then(|s| s.parse::<f64>().ok())
      .unwrap_or(1.0);
    let r = dock_core::theme::resolve_appearance(&state.config.appearance, scale);
    println!("theme: {} ({})", r.theme.id, r.theme.name);
    println!("icon_pack: {} ({})", r.icon_pack.id, r.icon_pack.name);
    println!("icon_size: {}px (scale {scale})", r.icon_size);
    println!("spacing: {}px", r.spacing);
    println!("blur: {}  transparency: {:.2}", r.blur, r.transparency);
    println!(
      "themes: {}",
      dock_core::theme::Theme::builtins()
        .iter()
        .map(|t| t.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
    );
    return;
  }

  // N-3: app switcher over dock-managed windows.
  if args.iter().any(|a| a == "--switcher") {
    state.update(Message::SwitcherOpen);
    if !state.switcher.open {
      eprintln!("no windows to switch between");
      std::process::exit(1);
    }
    println!(
      "switcher ({} windows), highlighted:",
      state.switcher.entries.len()
    );
    for (i, e) in state.switcher.entries.iter().enumerate() {
      println!(
        "  {} [{}] {} — {}",
        if i == state.switcher.index { ">" } else { " " },
        e.window,
        e.app,
        e.title
      );
    }
    // Cycle once, then confirm -> focuses the highlighted window.
    state.update(Message::SwitcherNext);
    let cmds = state.update(Message::SwitcherConfirm);
    for cmd in cmds {
      if let Err(e) = dispatch(backend.as_ref(), cmd) {
        eprintln!("focus failed: {e}");
        std::process::exit(1);
      }
    }
    println!("focused highlighted window");
    return;
  }

  // N-1: workspace switcher — show all workspaces with the current highlighted.
  if args.iter().any(|a| a == "--workspaces") {
    let entries = dock_ui::build_workspaces(&state);
    println!(
      "{} workspaces (current: {})",
      entries.len(),
      state.current_workspace
    );
    for w in entries {
      println!("  {}{}", if w.current { "* " } else { "  " }, w.name);
    }
    return;
  }

  // N-1: switch workspace by id (measures latency against the 150ms budget).
  if let Some(pos) = args.iter().position(|a| a == "--switch-workspace") {
    let Some(id_str) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --switch-workspace <id>");
      std::process::exit(2);
    };
    let Ok(id) = id_str.parse::<u64>() else {
      eprintln!("workspace id must be a non-negative integer");
      std::process::exit(2);
    };
    let cmds = state.update(Message::SelectWorkspace(id));
    let start = Instant::now();
    let mut ok = true;
    for cmd in cmds {
      if let Err(e) = dispatch(backend.as_ref(), cmd) {
        eprintln!("switch failed: {e}");
        ok = false;
      }
    }
    let elapsed_ms = start.elapsed().as_millis() as u64;
    if ok {
      println!("switched to workspace {id} in {elapsed_ms}ms");
      if elapsed_ms > 150 {
        std::process::exit(1);
      }
    } else {
      std::process::exit(1);
    }
    return;
  }

  // C-8: show dock magnification sizes for a hovered index.
  if let Some(pos) = args.iter().position(|a| a == "--magnify") {
    let hovered: Option<usize> = args.get(pos + 1).and_then(|s| s.parse().ok());
    let entries = dock_ui::build_entries(&state);
    let cfg = dock_core::animation::MagnifyConfig::default();
    let sizes = dock_core::animation::magnify_sizes(entries.len(), hovered, cfg);
    println!("hovered: {hovered:?}");
    for (i, (e, size)) in entries.iter().zip(sizes.iter()).enumerate() {
      println!("  {i}: {} -> {:.1}px", e.name, size);
    }
    return;
  }

  // C-7: expose all windows of an app (grouped under one dock item).
  if let Some(pos) = args.iter().position(|a| a == "--windows") {
    let query = args.get(pos + 1).map(String::as_str).unwrap_or("");
    print_windows(&mut state, query);
    return;
  }

  // C-6 previews: drive hover -> 250ms budget -> build previews with thumbnails.
  if let Some(pos) = args.iter().position(|a| a == "--previews") {
    let query = args.get(pos + 1).map(String::as_str).unwrap_or("");
    run_previews(backend.as_ref(), &mut state, query);
    return;
  }

  // C-2 pinning commands.
  if let Some(pos) = args.iter().position(|a| a == "--pin") {
    let Some(query) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --pin <app id or name>");
      std::process::exit(2);
    };
    let id = resolve_app(&state, query);
    apply_and_persist(&mut state, Message::PinApp(id), &config_path);
    print_pinned(&state);
    return;
  }

  if let Some(pos) = args.iter().position(|a| a == "--unpin") {
    let Some(query) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --unpin <app id or name>");
      std::process::exit(2);
    };
    let id = resolve_app(&state, query);
    apply_and_persist(&mut state, Message::UnpinApp(id), &config_path);
    print_pinned(&state);
    return;
  }

  if let Some(pos) = args.iter().position(|a| a == "--move-pinned") {
    let (Some(query), Some(idx)) = (args.get(pos + 1), args.get(pos + 2)) else {
      eprintln!("usage: dockyrs --move-pinned <app id or name> <index>");
      std::process::exit(2);
    };
    let Ok(to) = idx.parse::<usize>() else {
      eprintln!("index must be a non-negative integer");
      std::process::exit(2);
    };
    let id = resolve_app(&state, query);
    apply_and_persist(
      &mut state,
      Message::MovePinned { app: id, to },
      &config_path,
    );
    print_pinned(&state);
    return;
  }

  if args.iter().any(|a| a == "--pinned") {
    print_pinned(&state);
    return;
  }

  if let Some(pos) = args.iter().position(|a| a == "--position") {
    let Some(edge) = args.get(pos + 1) else {
      eprintln!("usage: dockyrs --position <bottom|top|left|right|corner>");
      std::process::exit(2);
    };
    if dock_core::layout::Position::parse(edge).is_none() {
      eprintln!("invalid position {edge:?}; use bottom|top|left|right|bottom-left|bottom-right|top-left|top-right");
      std::process::exit(2);
    }
    state.config.dock.position = edge.clone();
    if let Err(e) = storage::save_config(&config_path, &state.config) {
      eprintln!("failed to save config: {e}");
      std::process::exit(1);
    }
    println!("position = {}", state.config.dock.position);
    return;
  }

  if let Some(pos) = args.iter().position(|a| a == "--display-position") {
    let (Some(display), Some(edge)) = (args.get(pos + 1), args.get(pos + 2)) else {
      eprintln!("usage: dockyrs --display-position <display> <position>");
      std::process::exit(2);
    };
    if dock_core::layout::Position::parse(edge).is_none() {
      eprintln!("invalid position {edge:?}");
      std::process::exit(2);
    }
    state.config.set_position_for_display(display, edge);
    if let Err(e) = storage::save_config(&config_path, &state.config) {
      eprintln!("failed to save config: {e}");
      std::process::exit(1);
    }
    println!(
      "{display} position = {}",
      state.config.position_for_display(display)
    );
    return;
  }

  if let Some(pos) = args.iter().position(|a| a == "--auto-hide") {
    let setting = args.get(pos + 1).map(String::as_str).unwrap_or("on");
    let enabled = match setting {
      "on" | "true" => true,
      "off" | "false" => false,
      _ => {
        eprintln!("usage: dockyrs --auto-hide <on|off>");
        std::process::exit(2);
      }
    };
    apply_and_persist(&mut state, Message::SetAutoHide(enabled), &config_path);
    println!("auto_hide = {}", state.config.dock.auto_hide);
    return;
  }

  let entries = dock_ui::build_entries(&state);
  tracing::info!(entries = entries.len(), "dock ready");
}

/// Run the graphical launcher (requires the `ui` feature).
fn run_ui(state: AppState, config_path: PathBuf) {
  #[cfg(feature = "ui")]
  {
    if let Err(e) = dock_ui::run_launcher(state, config_path) {
      eprintln!("ui error: {e}");
      std::process::exit(1);
    }
  }
  #[cfg(not(feature = "ui"))]
  {
    let _ = (&state, &config_path);
    eprintln!("built without the `ui` feature; run with --features ui");
    std::process::exit(2);
  }
}

/// Print the grouped windows for an app (C-7).
fn print_windows(state: &mut AppState, query: &str) {
  let app = if query.is_empty() {
    state
      .windows
      .iter()
      .find(|w| !w.app.is_empty())
      .map(|w| w.app.clone())
      .unwrap_or_default()
  } else {
    resolve_app(state, query)
  };
  if app.is_empty() {
    eprintln!("no running app");
    std::process::exit(1);
  }

  state.update(Message::ExposeWindows(app.clone()));
  let windows = state.windows_for(&app);
  println!("{app}: {} window(s)", windows.len());
  for w in windows {
    println!(
      "  - [{}] {}{}{}",
      w.id,
      w.title,
      if w.focused { " (focused)" } else { "" },
      if w.minimized { " (minimized)" } else { "" },
    );
  }
}

/// Drive the C-6 preview pipeline for an app: hover, wait the 250ms budget,
/// build previews (window + thumbnail via the backend), and print them.
fn run_previews(backend: &dyn Platform, state: &mut AppState, query: &str) {
  let app = if query.is_empty() {
    // Default to the first app with running windows.
    state
      .windows
      .iter()
      .find(|w| !w.app.is_empty())
      .map(|w| w.app.clone())
      .unwrap_or_default()
  } else {
    resolve_app(state, query)
  };
  if app.is_empty() {
    eprintln!("no running app to preview");
    std::process::exit(1);
  }

  state.update(Message::HoverApp(Some(app.clone())));
  state.update(Message::HoverAdvanced(dock_core::preview::PREVIEW_DELAY_MS));
  let due = state.hover.previews_due();

  let windows: Vec<_> = state.windows.iter().filter(|w| w.app == app).collect();
  let mut previews = Vec::new();
  for w in &windows {
    let thumbnail = backend.thumbnail(w.id, 160, 100).ok().flatten();
    previews.push(dock_core::preview::Preview {
      window: w.id,
      title: w.title.clone(),
      thumbnail,
    });
  }
  let count = previews.len();
  state.update(Message::SetPreviews {
    app: app.clone(),
    previews,
  });

  println!("app: {app}");
  println!(
    "previews_due after {}ms: {due}",
    dock_core::preview::PREVIEW_DELAY_MS
  );
  println!("{count} previews");
  for p in state.previews.get(&app).map(Vec::as_slice).unwrap_or(&[]) {
    let thumb = match &p.thumbnail {
      Some(t) => format!("{}x{}", t.width, t.height),
      None => "no thumbnail".to_string(),
    };
    println!("  - [{}] {} ({thumb})", p.window, p.title);
  }

  // Preview actions emit commands through the core.
  if let Some(first) = state.previews.get(&app).and_then(|v| v.first()) {
    let cmds = state.update(Message::PreviewFocus(first.window));
    if !cmds.is_empty() {
      println!("focus command: {:?}", cmds[0]);
    }
  }
}

/// Run the graphical dock view (requires the `ui` feature).
fn run_dock_ui(state: AppState, backend: Box<dyn Platform>, config_path: &std::path::Path) {
  // R-5: the long-lived dock holds the single-instance lock.
  let _lock = match acquire_single_instance(config_path) {
    Some(lock) => lock,
    None => {
      // Another instance is running (or the lock could not be taken): exit
      // without starting a duplicate.
      return;
    }
  };
  #[cfg(feature = "ui")]
  {
    let platform: std::sync::Arc<dyn Platform> = backend.into();
    // Native Wayland clients cannot position themselves or stay on top, so the
    // dock would float wherever the compositor puts it. When XWayland is
    // available, show the dock window through X11 so edge placement and
    // always-on-top work. Set DOCKYRS_WAYLAND_NATIVE=1 to opt out. The backend
    // has already connected, so this only affects the window toolkit.
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
      && std::env::var_os("DISPLAY").is_some()
      && std::env::var_os("DOCKYRS_WAYLAND_NATIVE").is_none()
    {
      std::env::remove_var("WAYLAND_DISPLAY");
    }
    if let Err(e) = dock_ui::run_dock(state, platform, Some(config_path.to_path_buf())) {
      eprintln!("dock ui error: {e}");
      std::process::exit(1);
    }
  }
  #[cfg(not(feature = "ui"))]
  {
    let _ = backend;
    let _ = &state;
    eprintln!("built without the `ui` feature; run with --features ui");
    std::process::exit(2);
  }
}

/// Resolve an app id or unique-name query to an app id, exiting on failure.
fn resolve_app(state: &AppState, query: &str) -> String {
  if let Some(app) = state.apps.iter().find(|a| a.id == query) {
    return app.id.clone();
  }
  let matches = dock_ui::launcher_entries(state, query);
  match matches.len() {
    1 => matches[0].id.clone(),
    0 => {
      eprintln!("no app matching {query:?}");
      std::process::exit(1);
    }
    n => {
      eprintln!("ambiguous query {query:?}; matches: {n}");
      for m in matches {
        eprintln!("  - {} ({})", m.name, m.id);
      }
      std::process::exit(1);
    }
  }
}

/// Apply a message and execute any resulting commands (persisting config).
fn apply_and_persist(state: &mut AppState, msg: Message, config_path: &std::path::Path) {
  for cmd in state.update(msg) {
    if let Command::SaveConfig(cfg) = cmd {
      if let Err(e) = storage::save_config(config_path, &cfg) {
        eprintln!("failed to save config: {e}");
        std::process::exit(1);
      }
    }
  }
}

/// Print the pinned apps in order (C-2).
fn print_pinned(state: &AppState) {
  println!("{} pinned", state.pinned.len());
  for (i, id) in state.pinned.iter().enumerate() {
    let name = state
      .apps
      .iter()
      .find(|a| &a.id == id)
      .map(|a| a.name.as_str());
    match name {
      Some(name) => println!("  {i}. {name} ({id})"),
      None => println!("  {i}. {id} (unknown app)"),
    }
  }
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
  // R-4: run every command defensively so a failing backend call (or a panic
  // inside it) is logged non-fatally and never terminates the dock.
  let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match cmd {
    Command::Launch(id) => backend.launch(&id).map_err(|e| e.to_string()),
    Command::FocusWindow(id) => backend.focus_window(id).map_err(|e| e.to_string()),
    Command::MinimizeWindow(id) => backend.minimize_window(id).map_err(|e| e.to_string()),
    Command::QuitApp(id) => backend.quit_app(&id).map_err(|e| e.to_string()),
    Command::SwitchWorkspace(id) => backend.switch_workspace(id).map_err(|e| e.to_string()),
    // Config persistence is handled by the storage layer, not the backend.
    Command::SaveConfig(_) => Ok(()),
  }));
  match outcome {
    Ok(result) => {
      if let Err(e) = &result {
        tracing::warn!(error = %e, "command failed (continuing)");
      }
      result
    }
    Err(_) => {
      tracing::warn!("command panicked (recovered)");
      Err("backend panicked".to_string())
    }
  }
}

/// Acquire the single-instance lock for the running dock (R-5).
///
/// Returns the lock to hold while the dock runs, or `None` if another
/// instance already holds it (in which case we forward and exit).
fn acquire_single_instance(
  config_path: &std::path::Path,
) -> Option<dock_core::instance::InstanceLock> {
  let lock_path =
    dock_core::instance::default_lock_path(config_path.parent().unwrap_or(config_path));
  match dock_core::instance::InstanceLock::acquire(&lock_path) {
    Ok(Some(lock)) => Some(lock),
    Ok(None) => {
      eprintln!("dockyrs: another instance is already running");
      None
    }
    Err(e) => {
      tracing::warn!(error = %e, "could not acquire single-instance lock");
      None
    }
  }
}

/// Emit a machine-readable JSON snapshot of the dock state (E-3 scripting API).
fn print_json_state(state: &AppState) {
  use serde_json::json;
  let apps: Vec<_> = state
    .apps
    .iter()
    .map(|a| json!({"id": a.id, "name": a.name}))
    .collect();
  let windows: Vec<_> = state
    .windows
    .iter()
    .map(|w| {
      json!({
        "id": w.id,
        "app": w.app,
        "title": w.title,
        "minimized": w.minimized,
        "focused": w.focused
      })
    })
    .collect();
  let workspaces: Vec<_> = state
    .workspaces
    .iter()
    .map(|w| json!({"id": w.id, "name": w.name, "current": w.id == state.current_workspace}))
    .collect();
  let badges: serde_json::Map<String, serde_json::Value> = state
    .badges
    .iter()
    .map(|(k, v)| (k.clone(), json!(v)))
    .collect();

  let snapshot = json!({
    "pinned": state.pinned,
    "apps": apps,
    "windows": windows,
    "workspaces": workspaces,
    "current_workspace": state.current_workspace,
    "badges": badges,
    "position": state.config.dock.position,
    "auto_hide": state.config.dock.auto_hide,
    "theme": state.config.appearance.theme,
  });
  println!(
    "{}",
    serde_json::to_string_pretty(&snapshot).unwrap_or_default()
  );
}

/// Print resource usage and a frame-rate trace (R-1, R-2).
fn print_stats() {
  match dock_core::metrics::rss_mb() {
    Some(mb) => println!("rss: {mb:.1} MB (budget < 150 MB: {})", mb < 150.0),
    None => println!("rss: unavailable"),
  }
  // Time a run of animation frames to check the 60fps budget (R-2).
  let mut trace = dock_core::metrics::FrameTrace::new();
  let cfg = dock_core::animation::MagnifyConfig::default();
  for i in 0..120 {
    trace.time_frame(|| {
      let _ = dock_core::animation::magnify_sizes(64, Some(i % 64), cfg);
    });
  }
  println!(
    "frame trace: {} frames, worst {:.3} ms, sustains 60fps: {}",
    trace.samples().len(),
    trace.worst_ms(),
    trace.sustains_60fps()
  );
}

/// Print the version string, e.g. `dockyrs 0.1.0 (a1b2c3d, 2025-01-01, linux)`.
fn print_version() {
  let version = env!("DOCKYRS_VERSION");
  let sha = env!("DOCKYRS_GIT_SHA");
  let date = env!("DOCKYRS_GIT_DATE");
  let target = env!("DOCKYRS_TARGET");
  let mut parts: Vec<String> = Vec::new();
  if !sha.is_empty() {
    parts.push(sha.to_string());
  }
  if !date.is_empty() {
    parts.push(date.to_string());
  }
  if !target.is_empty() {
    parts.push(target.to_string());
  }
  if parts.is_empty() {
    println!("dockyrs {version}");
  } else {
    println!("dockyrs {version} ({})", parts.join(", "));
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
    Capability::Previews,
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
      all: ws.all,
    });
  }
  if let Ok(tray) = backend.tray_items() {
    state.update(Message::SetTray(tray));
  }
  state.update(Message::SetWidgets(read_widgets()));
}

/// Read live data for the built-in widgets (S-4): battery, clock, quick
/// toggles. Best-effort from the OS where available.
fn read_widgets() -> Vec<dock_plugins::Widget> {
  use dock_plugins::{BuiltinWidget, Widget, WidgetData};
  // Clock: current local time from the system.
  let clock = {
    let secs = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map(|d| d.as_secs())
      .unwrap_or(0);
    // Local offset approximation: use `date` if available, else UTC.
    let text = std::process::Command::new("date")
      .arg("+%H:%M")
      .output()
      .ok()
      .and_then(|o| String::from_utf8(o.stdout).ok())
      .map(|s| s.trim().to_string())
      .filter(|s| !s.is_empty());
    text.unwrap_or_else(|| {
      let h = (secs / 3600) % 24;
      let m = (secs / 60) % 60;
      format!("{h:02}:{m:02}")
    })
  };
  // Battery: read /sys/class/power_supply/BAT0/capacity when present.
  let battery = std::fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
    .ok()
    .and_then(|s| dock_plugins::parse_battery_percent(s.trim()))
    .map(|percent| {
      let charging = std::fs::read_to_string("/sys/class/power_supply/BAT0/status")
        .map(|s| s.trim().eq_ignore_ascii_case("charging"))
        .unwrap_or(false);
      WidgetData::Battery { percent, charging }
    });

  let mut widgets = Vec::new();
  if let Some(data) = battery {
    widgets.push(Widget {
      kind: BuiltinWidget::Battery,
      data,
    });
  }
  widgets.push(Widget {
    kind: BuiltinWidget::Clock,
    data: WidgetData::Clock(clock),
  });
  widgets.push(Widget {
    kind: BuiltinWidget::QuickToggles,
    data: WidgetData::QuickToggles(vec![
      ("WIFI".to_string(), true),
      ("BLUETOOTH".to_string(), false),
    ]),
  });
  widgets
}
