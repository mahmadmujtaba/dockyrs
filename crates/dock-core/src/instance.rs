//! Single-instance guard (feature R-5).
//!
//! Uses an exclusive lock file in the OS data/config directory. The first
//! instance acquires the lock; a second instance detects that and can forward
//! its arguments to the running instance instead of starting a duplicate.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Holds the single-instance lock for the lifetime of the dock process.
///
/// Dropping it releases the lock and removes the file.
pub struct InstanceLock {
  path: PathBuf,
  _file: File,
}

impl InstanceLock {
  /// Try to acquire the lock at `path`.
  ///
  /// Returns `Ok(Some(lock))` when this process now owns the lock, or
  /// `Ok(None)` when another instance already holds it (R-5).
  pub fn acquire(path: &Path) -> std::io::Result<Option<Self>> {
    if let Some(parent) = path.parent() {
      std::fs::create_dir_all(parent)?;
    }
    // `create_new(true)` is atomic: it fails if the file already exists.
    match OpenOptions::new().write(true).create_new(true).open(path) {
      Ok(mut file) => {
        // Record our PID so a stale lock can be diagnosed.
        let _ = writeln!(file, "{}", std::process::id());
        Ok(Some(Self {
          path: path.to_path_buf(),
          _file: file,
        }))
      }
      Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
        // A stale lock (process no longer running) is reclaimed.
        if is_stale(path) {
          let _ = std::fs::remove_file(path);
          return Self::acquire(path);
        }
        Ok(None)
      }
      Err(e) => Err(e),
    }
  }

  pub fn path(&self) -> &Path {
    &self.path
  }
}

impl Drop for InstanceLock {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.path);
  }
}

/// Whether a lock file is stale (its recorded PID is no longer alive).
fn is_stale(path: &Path) -> bool {
  let Ok(text) = std::fs::read_to_string(path) else {
    return true;
  };
  let Ok(pid) = text.trim().parse::<u32>() else {
    return true;
  };
  // On Linux, /proc/<pid> exists iff the process is alive.
  let proc_ok = Path::new("/proc").exists();
  if proc_ok {
    !Path::new(&format!("/proc/{pid}")).exists()
  } else {
    false
  }
}

/// Default lock path (next to the config file).
pub fn default_lock_path(config_dir: &Path) -> PathBuf {
  config_dir.join("dockyrs.lock")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn second_acquire_returns_none_while_held() {
    let dir = std::env::temp_dir().join(format!("dockyrs-lock-{}", std::process::id()));
    let path = dir.join("dockyrs.lock");
    let _ = std::fs::remove_dir_all(&dir);

    let first = InstanceLock::acquire(&path).unwrap();
    assert!(first.is_some());

    // A second acquire (even from the same process) sees the existing lock.
    let second = InstanceLock::acquire(&path).unwrap();
    assert!(second.is_none());

    // Dropping the first releases the lock so a later acquire succeeds.
    drop(first);
    let third = InstanceLock::acquire(&path).unwrap();
    assert!(third.is_some());
    std::fs::remove_dir_all(&dir).ok();
  }

  #[test]
  fn stale_lock_is_reclaimed() {
    let dir = std::env::temp_dir().join(format!("dockyrs-lock-stale-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("dockyrs.lock");
    // Write a lock with a PID that cannot exist.
    std::fs::write(&path, "999999999\n").unwrap();
    let lock = InstanceLock::acquire(&path).unwrap();
    assert!(lock.is_some(), "a stale lock should be reclaimed");
    std::fs::remove_dir_all(&dir).ok();
  }
}
