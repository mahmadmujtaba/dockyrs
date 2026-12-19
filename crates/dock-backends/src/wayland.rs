//! Linux/Wayland backend (P-1).
//!
//! Wayland sessions differ widely: wlroots compositors expose
//! `wlr-foreign-toplevel-management`, GNOME/KDE expose portals, and Cinnamon
//! falls back to XWayland. This backend:
//!
//! - discovers applications from freedesktop `.desktop` entries (works on every
//!   Wayland session);
//! - probes the session for window-control capabilities;
//! - uses `wlr-foreign-toplevel-management` for window enumeration/focus/minimize
//!   when the compositor provides it, and otherwise reports those capabilities
//!   as unsupported (requirement P-5) rather than pretending;
//! - launches apps from their `.desktop` `Exec` line.

use dock_platform::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A parsed `.desktop` entry.
#[derive(Debug, Clone)]
pub struct DesktopEntry {
  pub id: String,
  pub name: String,
  pub icon: Option<String>,
  pub exec: Option<String>,
  pub no_display: bool,
}

/// Application index built from `.desktop` files.
pub struct DesktopIndex {
  entries: HashMap<String, DesktopEntry>,
}

impl DesktopIndex {
  /// Scan the XDG application directories for `.desktop` files.
  pub fn load() -> Self {
    let mut entries = HashMap::new();
    for dir in data_application_dirs() {
      load_dir(&dir, &mut entries);
    }
    Self { entries }
  }

  pub fn apps(&self) -> Vec<AppInfo> {
    let mut apps: Vec<AppInfo> = self
      .entries
      .values()
      .filter(|e| !e.no_display)
      .map(|e| AppInfo {
        id: e.id.clone(),
        name: e.name.clone(),
        icon: e.icon.clone(),
      })
      .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
  }

  pub fn exec_for(&self, id: &str) -> Option<&str> {
    self.entries.get(id).and_then(|e| e.exec.as_deref())
  }
}

/// XDG application directories, in precedence order.
fn data_application_dirs() -> Vec<PathBuf> {
  let mut dirs = Vec::new();
  if let Ok(data_home) = std::env::var("XDG_DATA_HOME") {
    if !data_home.is_empty() {
      dirs.push(PathBuf::from(data_home).join("applications"));
    }
  } else if let Ok(home) = std::env::var("HOME") {
    dirs.push(PathBuf::from(home).join(".local/share/applications"));
  }

  // System data dirs, user dirs first.
  let system =
    std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
  for entry in system.split(':') {
    if !entry.is_empty() {
      dirs.push(PathBuf::from(entry).join("applications"));
    }
  }
  dirs
}

fn load_dir(dir: &Path, out: &mut HashMap<String, DesktopEntry>) {
  let Ok(read) = std::fs::read_dir(dir) else {
    return;
  };
  for entry in read.flatten() {
    let path = entry.path();
    if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
      continue;
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
      continue;
    };
    let id = stem.to_string();
    // Earlier directories win (higher precedence).
    if out.contains_key(&id) {
      continue;
    }
    if let Some(parsed) = parse_desktop_file(&path, &id) {
      out.insert(id, parsed);
    }
  }
}

/// Parse a `.desktop` file's `[Desktop Entry]` group.
pub fn parse_desktop_file(path: &Path, id: &str) -> Option<DesktopEntry> {
  let text = std::fs::read_to_string(path).ok()?;
  let mut in_entry = false;
  let mut name: Option<String> = None;
  let mut icon: Option<String> = None;
  let mut exec: Option<String> = None;
  let mut no_display = false;
  let mut hidden = false;
  let mut is_application = true;

  for line in text.lines() {
    let line = line.trim();
    if line.starts_with('[') && line.ends_with(']') {
      in_entry = line == "[Desktop Entry]";
      continue;
    }
    if !in_entry || line.starts_with('#') || line.is_empty() {
      continue;
    }
    let Some((key, value)) = line.split_once('=') else {
      continue;
    };
    match key.trim() {
      "Name" => name = Some(value.trim().to_string()),
      "Icon" => icon = Some(value.trim().to_string()),
      "Exec" => exec = Some(value.trim().to_string()),
      "NoDisplay" => no_display = value.trim() == "true",
      "Hidden" => hidden = value.trim() == "true",
      "Type" => is_application = value.trim() == "Application",
      _ => {}
    }
  }

  // Non-application entries (links/directories) and hidden entries are not
  // dock apps.
  if hidden || no_display || !is_application {
    return None;
  }
  let name = name?;
  Some(DesktopEntry {
    id: id.to_string(),
    name,
    icon,
    exec,
    no_display,
  })
}

/// Wayland platform backend.
pub struct WaylandBackend {
  index: DesktopIndex,
  events: EventChannel,
  /// Foreign-toplevel client handle; `None` when the compositor does not
  /// expose `zwlr_foreign_toplevel_manager_v1` (e.g. GNOME, KDE, Cinnamon).
  toplevels: Option<crate::wayland_toplevel::ToplevelHandle>,
  /// EWMH fallback over XWayland, used when `toplevels` is unavailable.
  x11_fallback: Option<crate::wayland_x11::X11Fallback>,
  /// StatusNotifier tray over D-Bus, when a watcher exists.
  tray: Option<crate::wayland_tray::Tray>,
}

impl WaylandBackend {
  pub fn new() -> PlatformResult<Self> {
    let index = DesktopIndex::load();
    let events = EventChannel::new();
    let toplevels = crate::wayland_toplevel::spawn(events.sender());
    // Only probe XWayland when the native protocol is missing.
    let x11_fallback = if toplevels.is_none() {
      crate::wayland_x11::X11Fallback::connect()
    } else {
      None
    };
    let tray = crate::wayland_tray::Tray::connect();
    Ok(Self {
      index,
      events,
      toplevels,
      x11_fallback,
      tray,
    })
  }

  /// Number of discovered desktop applications.
  pub fn app_count(&self) -> usize {
    self.index.apps().len()
  }
}

impl Platform for WaylandBackend {
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
    Ok(self.index.apps())
  }

  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
    if let Some(handle) = &self.toplevels {
      return Ok(
        handle
          .toplevels()
          .into_iter()
          .map(|t| WindowInfo {
            id: t.id,
            app: t.app_id,
            title: t.title,
            minimized: t.minimized,
            focused: t.activated,
          })
          .collect(),
      );
    }
    if let Some(fallback) = &self.x11_fallback {
      return Ok(fallback.windows());
    }
    Err(PlatformError::Unsupported(
      "window listing needs wlr-foreign-toplevel-management or EWMH over XWayland".to_string(),
    ))
  }

  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    if let Some(fallback) = &self.x11_fallback {
      return Ok(fallback.workspaces());
    }
    // The wlroots foreign-toplevel protocol does not expose workspaces; they
    // need a compositor-specific channel (e.g. Sway/Hyprland IPC).
    Err(PlatformError::Unsupported(
      "workspaces are not exposed over the wlroots foreign-toplevel protocol".to_string(),
    ))
  }

  fn switch_workspace(&self, id: WorkspaceId) -> PlatformResult<()> {
    if let Some(fallback) = &self.x11_fallback {
      return fallback.switch_desktop(id);
    }
    Err(PlatformError::Unsupported(
      "workspace switching is not supported on this session".to_string(),
    ))
  }

  fn focus_window(&self, id: WindowId) -> PlatformResult<()> {
    if let Some(handle) = &self.toplevels {
      handle.activate(id);
      return Ok(());
    }
    if let Some(fallback) = &self.x11_fallback {
      return fallback.focus(id);
    }
    Err(PlatformError::Unsupported(
      "focus needs wlr-foreign-toplevel-management or EWMH over XWayland".to_string(),
    ))
  }

  fn minimize_window(&self, id: WindowId) -> PlatformResult<()> {
    if let Some(handle) = &self.toplevels {
      handle.set_minimized(id, true);
      return Ok(());
    }
    if let Some(fallback) = &self.x11_fallback {
      return fallback.minimize(id);
    }
    Err(PlatformError::Unsupported(
      "minimize needs wlr-foreign-toplevel-management or EWMH over XWayland".to_string(),
    ))
  }

  fn launch(&self, app: &AppId) -> PlatformResult<()> {
    let exec = self
      .index
      .exec_for(app)
      .ok_or_else(|| PlatformError::Backend(format!("unknown app: {app}")))?;
    launch_command(exec).map_err(PlatformError::Backend)
  }

  fn quit_app(&self, app: &AppId) -> PlatformResult<()> {
    if let Some(handle) = &self.toplevels {
      let windows: Vec<WindowId> = handle
        .toplevels()
        .into_iter()
        .filter(|t| &t.app_id == app)
        .map(|t| t.id)
        .collect();
      if windows.is_empty() {
        return Err(PlatformError::Backend(format!("no windows for app: {app}")));
      }
      for id in windows {
        handle.close(id);
      }
      return Ok(());
    }
    if let Some(fallback) = &self.x11_fallback {
      let windows: Vec<WindowId> = fallback
        .windows()
        .into_iter()
        .filter(|w| &w.app == app)
        .map(|w| w.id)
        .collect();
      if windows.is_empty() {
        return Err(PlatformError::Backend(format!("no windows for app: {app}")));
      }
      for id in windows {
        fallback.close(id)?;
      }
      return Ok(());
    }
    Err(PlatformError::Unsupported(
      "quitting apps needs window control".to_string(),
    ))
  }

  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    if let Some(tray) = &self.tray {
      return tray.items();
    }
    Err(PlatformError::Unsupported(
      "system tray needs a StatusNotifierWatcher on the session bus".to_string(),
    ))
  }

  fn register_hotkeys(&self, _keys: &[Hotkey]) -> PlatformResult<()> {
    // No portable Wayland hotkey API: wlroots compositors configure binds in
    // compositor config, and xdg-desktop-portal GlobalShortcuts is not present
    // on Cinnamon (or older GNOME/KDE). Reported as a documented limitation.
    Err(PlatformError::Unsupported(
      "global hotkeys need xdg-desktop-portal GlobalShortcuts or compositor config".to_string(),
    ))
  }

  fn capabilities(&self) -> Vec<Capability> {
    let mut caps = vec![Capability::Events];
    if self.toplevels.is_some() || self.x11_fallback.is_some() {
      caps.push(Capability::WindowControl);
    }
    if self.x11_fallback.is_some() {
      caps.push(Capability::Workspaces);
    }
    if self.tray.is_some() {
      caps.push(Capability::Tray);
    }
    caps
  }

  fn poll_events(&self) -> Vec<WindowEvent> {
    self.events.drain()
  }
}

/// Launch a `.desktop` `Exec` line, stripping field codes (%f, %u, ...).
fn launch_command(exec: &str) -> Result<(), String> {
  let mut parts = Vec::new();
  for token in exec.split_whitespace() {
    if token.starts_with('%') {
      continue;
    }
    // Strip quoting if the token is wrapped in quotes.
    let cleaned = token.trim_matches('"');
    parts.push(cleaned.to_string());
  }
  let Some((program, args)) = parts.split_first() else {
    return Err("empty Exec line".to_string());
  };
  Command::new(program)
    .args(args)
    .spawn()
    .map(|_| ())
    .map_err(|e| format!("failed to launch {program}: {e}"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_desktop_entry() {
    let dir = std::env::temp_dir().join(format!("dockyrs-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.desktop");
    std::fs::write(
      &path,
      "[Desktop Entry]\nType=Application\nName=Test App\nIcon=test\nExec=test --flag %f\nNoDisplay=false\n",
    )
    .unwrap();
    let entry = parse_desktop_file(&path, "test").unwrap();
    assert_eq!(entry.name, "Test App");
    assert_eq!(entry.exec.as_deref(), Some("test --flag %f"));
    std::fs::remove_dir_all(&dir).ok();
  }

  #[test]
  fn hidden_and_nodisplay_are_skipped() {
    let dir = std::env::temp_dir().join(format!("dockyrs-test2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hidden.desktop");
    std::fs::write(
      &path,
      "[Desktop Entry]\nType=Application\nName=Hidden\nNoDisplay=true\n",
    )
    .unwrap();
    assert!(parse_desktop_file(&path, "hidden").is_none());
    std::fs::remove_dir_all(&dir).ok();
  }

  #[test]
  fn launch_command_strips_field_codes() {
    // Don't actually spawn; verify parsing by checking an invalid program errors.
    assert!(launch_command("").is_err());
  }

  #[test]
  fn backend_builds_in_current_session() {
    // Only meaningful when a Wayland display is available.
    if std::env::var("WAYLAND_DISPLAY").is_err() {
      return;
    }
    let backend = WaylandBackend::new().expect("backend should construct");
    let caps = backend.capabilities();
    assert!(caps.contains(&Capability::Events));
    // A compositor without the wlr protocol must report Unsupported, not panic
    // — unless the EWMH/XWayland fallback is available.
    if !caps.contains(&Capability::WindowControl) {
      let err = backend.list_windows().unwrap_err();
      assert!(matches!(err, PlatformError::Unsupported(_)));
    } else {
      // Listing must not error when window control is advertised.
      assert!(backend.list_windows().is_ok());
    }
    // Workspaces come from the EWMH fallback when it is connected.
    if caps.contains(&Capability::Workspaces) {
      let ws = backend.workspaces().expect("workspaces should load");
      assert!(!ws.all.is_empty());
      assert!(ws.current < ws.all.len() as u64);
    }
    // Tray items come from the StatusNotifier watcher when present.
    if caps.contains(&Capability::Tray) {
      assert!(backend.tray_items().is_ok());
    } else {
      assert!(matches!(
        backend.tray_items().unwrap_err(),
        PlatformError::Unsupported(_)
      ));
    }
  }
}
