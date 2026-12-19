//! Windows app discovery and launch (C-1).
//!
//! Discovers Start Menu shortcuts (`.lnk`) from the per-user and all-users
//! Start Menu program folders and launches them through the shell. Other
//! `Platform` capabilities are not implemented yet (P-4) and report
//! `Unsupported`.

use dock_platform::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Start Menu program directories.
fn start_menu_dirs() -> Vec<PathBuf> {
  let mut dirs = Vec::new();
  if let Ok(appdata) = std::env::var("APPDATA") {
    if !appdata.is_empty() {
      dirs.push(PathBuf::from(appdata).join("Microsoft/Windows/Start Menu/Programs"));
    }
  }
  if let Ok(programdata) = std::env::var("ProgramData") {
    if !programdata.is_empty() {
      dirs.push(PathBuf::from(programdata).join("Microsoft/Windows/Start Menu/Programs"));
    }
  }
  dirs
}

/// Walk a directory tree collecting `.lnk` shortcut paths.
fn collect_shortcuts(dir: &Path, out: &mut Vec<PathBuf>) {
  let Ok(read) = std::fs::read_dir(dir) else {
    return;
  };
  for entry in read.flatten() {
    let path = entry.path();
    if path.is_dir() {
      collect_shortcuts(&path, out);
    } else if path.extension().and_then(|e| e.to_str()) == Some("lnk") {
      out.push(path);
    }
  }
}

/// The display name for a shortcut is its file stem.
fn shortcut_name(path: &Path) -> Option<String> {
  path
    .file_stem()
    .and_then(|s| s.to_str())
    .map(|s| s.to_string())
}

/// Windows platform backend (C-1 discovery/launch; rest returns `Unsupported`).
pub struct WindowsBackend {
  index: HashMap<String, PathBuf>,
}

impl WindowsBackend {
  pub fn new() -> PlatformResult<Self> {
    let mut shortcuts = Vec::new();
    for dir in start_menu_dirs() {
      collect_shortcuts(&dir, &mut shortcuts);
    }
    let mut index = HashMap::new();
    for path in shortcuts {
      if let Some(name) = shortcut_name(&path) {
        index.entry(name).or_insert(path);
      }
    }
    Ok(Self { index })
  }
}

impl Platform for WindowsBackend {
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
    let mut apps: Vec<AppInfo> = self
      .index
      .keys()
      .map(|name| AppInfo {
        id: name.clone(),
        name: name.clone(),
        icon: None,
      })
      .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
  }

  fn launch(&self, app: &AppId) -> PlatformResult<()> {
    let path = self
      .index
      .get(app)
      .ok_or_else(|| PlatformError::Backend(format!("unknown app: {app}")))?;
    // `start` launches a shortcut through the shell (like double-clicking).
    Command::new("cmd")
      .args(["/C", "start", "", &path.to_string_lossy()])
      .spawn()
      .map(|_| ())
      .map_err(|e| PlatformError::Backend(format!("start: {e}")))
  }

  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
    Err(PlatformError::Unsupported(
      "window listing is not implemented on Windows yet (P-4)".to_string(),
    ))
  }
  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    Err(PlatformError::Unsupported(
      "workspaces are not implemented on Windows yet (P-4)".to_string(),
    ))
  }
  fn focus_window(&self, _id: WindowId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on Windows yet (P-4)".to_string(),
    ))
  }
  fn minimize_window(&self, _id: WindowId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on Windows yet (P-4)".to_string(),
    ))
  }
  fn quit_app(&self, _app: &AppId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on Windows yet (P-4)".to_string(),
    ))
  }
  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    Err(PlatformError::Unsupported(
      "not implemented on Windows yet (P-4)".to_string(),
    ))
  }
  fn register_hotkeys(&self, _keys: &[Hotkey]) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on Windows yet (P-4)".to_string(),
    ))
  }

  fn capabilities(&self) -> Vec<Capability> {
    vec![Capability::Events]
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn shortcut_name_is_file_stem() {
    let p = Path::new("/x/Start Menu/Programs/Firefox.lnk");
    assert_eq!(shortcut_name(p).as_deref(), Some("Firefox"));
  }
}
