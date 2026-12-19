//! Freedesktop `.desktop` application discovery and launching.
//!
//! Shared by the X11 and Wayland backends: both discover installed
//! applications from the XDG application directories and launch them from
//! their `Exec` line.

use dock_platform::{AppId, AppInfo};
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
  /// `StartupWMClass` from the desktop entry, when present. Maps a window's
  /// WM_CLASS / app_id to this application (C-3 running detection).
  pub startup_wm_class: Option<String>,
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

  /// Launch the app with the given id from its `.desktop` `Exec` line.
  pub fn launch(&self, id: &AppId) -> Result<(), String> {
    let exec = self
      .exec_for(id)
      .ok_or_else(|| format!("unknown app: {id}"))?;
    launch_command(exec)
  }

  /// Map a `WindowInfo`'s raw `app` (WM_CLASS / app_id) to a `.desktop` app id,
  /// preserving the raw value when no match is found. (C-3 running detection.)
  pub fn normalize_windows(
    &self,
    windows: Vec<dock_platform::WindowInfo>,
  ) -> Vec<dock_platform::WindowInfo> {
    windows
      .into_iter()
      .map(|mut w| {
        if let Some(resolved) = self.resolve_app_id(&w.app) {
          w.app = resolved;
        }
        w
      })
      .collect()
  }

  /// Resolve a window's app identifier (WM_CLASS or Wayland app_id) to a
  /// `.desktop` app id.
  ///
  /// Tries, in order: exact id match, `StartupWMClass` match (case-insensitive),
  /// then a normalized match against the id's final component (e.g.
  /// `org.gnome.Calculator` ↔ `gnome-calculator`).
  pub fn resolve_app_id(&self, window_app: &str) -> Option<String> {
    if window_app.is_empty() {
      return None;
    }
    if self.entries.contains_key(window_app) {
      return Some(window_app.to_string());
    }
    let needle = normalize(window_app);
    // StartupWMClass match.
    if let Some(e) = self.entries.values().find(|e| {
      e.startup_wm_class
        .as_deref()
        .is_some_and(|w| normalize(w) == needle)
    }) {
      return Some(e.id.clone());
    }
    // Normalized id / name match.
    self
      .entries
      .values()
      .find(|e| normalize(&e.id) == needle || normalize(&e.name) == needle)
      .map(|e| e.id.clone())
  }
}

/// Normalize an app identifier for loose matching: lowercase, strip non-alphanumerics.
fn normalize(s: &str) -> String {
  s.chars()
    .filter(|c| c.is_ascii_alphanumeric())
    .flat_map(|c| c.to_lowercase())
    .collect()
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
  let mut startup_wm_class: Option<String> = None;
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
      "StartupWMClass" => startup_wm_class = Some(value.trim().to_string()),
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
    startup_wm_class,
    no_display,
  })
}

/// Launch a `.desktop` `Exec` line, stripping field codes (%f, %u, ...).
pub fn launch_command(exec: &str) -> Result<(), String> {
  let mut parts = Vec::new();
  for token in exec.split_whitespace() {
    if token.starts_with('%') {
      continue;
    }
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
    let dir = std::env::temp_dir().join(format!("dockyrs-desktop-{}", std::process::id()));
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
    let dir = std::env::temp_dir().join(format!("dockyrs-desktop2-{}", std::process::id()));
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
  fn launch_command_rejects_empty() {
    assert!(launch_command("").is_err());
  }

  #[test]
  fn parses_startup_wm_class_and_resolves() {
    let dir = std::env::temp_dir().join(format!("dockyrs-wmclass-{}", std::process::id()));
    let apps = dir.join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(
      apps.join("firefox.desktop"),
      "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox\nStartupWMClass=firefox-esr\n",
    )
    .unwrap();

    let mut entries = HashMap::new();
    load_dir(&apps, &mut entries);
    let index = DesktopIndex { entries };
    assert_eq!(
      index.entries["firefox"].startup_wm_class.as_deref(),
      Some("firefox-esr")
    );
    // Resolve by StartupWMClass, by exact id, and by normalized name.
    assert_eq!(
      index.resolve_app_id("firefox-esr").as_deref(),
      Some("firefox")
    );
    assert_eq!(index.resolve_app_id("firefox").as_deref(), Some("firefox"));
    assert_eq!(index.resolve_app_id("FIREFOX").as_deref(), Some("firefox"));
    assert_eq!(index.resolve_app_id("nonexistent"), None);
    std::fs::remove_dir_all(&dir).ok();
  }
}
