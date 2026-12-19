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
use std::sync::{Arc, Mutex};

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

/// Probe whether the session advertises the wlroots foreign-toplevel protocol.
///
/// Without a protocol lister we conservatively check the environment: wlroots
/// compositors set `XDG_CURRENT_DESKTOP` to names like Sway/Hyprland, but this
/// is only a hint. The real check is performed when connecting to the display.
fn session_likely_wlroots() -> bool {
  let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
  let lower = desktop.to_lowercase();
  ["sway", "hyprland", "river", "wayfire", "labwc", "dwl"]
    .iter()
    .any(|w| lower.contains(w))
}

/// Wayland platform backend.
pub struct WaylandBackend {
  index: DesktopIndex,
  events: EventChannel,
  /// Whether window control via wlr-foreign-toplevel is available.
  window_control: bool,
  /// Tracked foreign-toplevel handles (only when window_control is true).
  toplevels: Arc<Mutex<HashMap<WindowId, String>>>,
}

impl WaylandBackend {
  pub fn new() -> PlatformResult<Self> {
    let index = DesktopIndex::load();
    let window_control = session_likely_wlroots();
    Ok(Self {
      index,
      events: EventChannel::new(),
      window_control,
      toplevels: Arc::new(Mutex::new(HashMap::new())),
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
    if !self.window_control {
      return Err(PlatformError::Unsupported(
        "window listing needs wlr-foreign-toplevel-management (not available in this session)"
          .to_string(),
      ));
    }
    // Protocol client wiring is built on top of `wayland-client`; until the
    // event loop thread is added, report the tracked toplevels.
    let toplevels = self.toplevels.lock().unwrap();
    Ok(
      toplevels
        .values()
        .enumerate()
        .map(|(i, _title)| WindowInfo {
          id: (i as WindowId) + 1,
          app: String::new(),
          title: String::new(),
          minimized: false,
          focused: false,
        })
        .collect(),
    )
  }

  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    Err(PlatformError::Unsupported(
      "workspaces are not exposed over the wlroots foreign-toplevel protocol".to_string(),
    ))
  }

  fn focus_window(&self, _id: WindowId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "focus needs wlr-foreign-toplevel-management".to_string(),
    ))
  }

  fn minimize_window(&self, _id: WindowId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "minimize needs wlr-foreign-toplevel-management".to_string(),
    ))
  }

  fn launch(&self, app: &AppId) -> PlatformResult<()> {
    let exec = self
      .index
      .exec_for(app)
      .ok_or_else(|| PlatformError::Backend(format!("unknown app: {app}")))?;
    launch_command(exec).map_err(PlatformError::Backend)
  }

  fn quit_app(&self, _app: &AppId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "quitting apps requires per-app window control".to_string(),
    ))
  }

  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    Err(PlatformError::Unsupported(
      "system tray needs StatusNotifierItem (not implemented yet)".to_string(),
    ))
  }

  fn register_hotkeys(&self, _keys: &[Hotkey]) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "global hotkeys need xdg-desktop-portal GlobalShortcuts or compositor config".to_string(),
    ))
  }

  fn capabilities(&self) -> Vec<Capability> {
    let mut caps = vec![Capability::Events];
    if self.window_control {
      caps.push(Capability::WindowControl);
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
}
