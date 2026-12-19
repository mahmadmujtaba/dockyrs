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
  /// The open lock file. Kept in an `Option` so `Drop` can close the handle
  /// *before* removing the path (on Windows an open file cannot be deleted).
  file: Option<File>,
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
        let _ = file.flush();
        Ok(Some(Self {
          path: path.to_path_buf(),
          file: Some(file),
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
    // Close the handle first: Windows refuses to delete an open file.
    self.file.take();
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
  !process_is_alive(pid)
}

/// Whether a process with `pid` currently exists.
///
/// Platform-specific, using only what is available without extra system
/// crates:
/// - Linux: `/proc/<pid>` exists iff the process is alive.
/// - Other Unix (macOS/BSD): `kill(pid, 0)` via libc.
/// - Windows: `tasklist` filtered to the PID.
///
/// When liveness cannot be determined the PID is treated as alive so a
/// running instance is never displaced.
#[cfg(target_os = "linux")]
fn process_is_alive(pid: u32) -> bool {
  Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(all(unix, not(target_os = "linux")))]
fn process_is_alive(pid: u32) -> bool {
  // `kill(pid, 0)` performs error checking without sending a signal:
  // 0 => alive or owned by us; -1 with EPERM => alive (owned by another user);
  // -1 with ESRCH => no such process.
  let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
  if rc == 0 {
    return true;
  }
  // EPERM means the process exists but is not ours to signal.
  std::io::Error::last_os_error().kind() == std::io::ErrorKind::PermissionDenied
}

#[cfg(windows)]
fn process_is_alive(pid: u32) -> bool {
  // `tasklist /FI "PID eq <pid>" /NH /FO CSV` prints one quoted line with the
  // PID when the process exists, or an info line when it does not.
  let output = std::process::Command::new("tasklist")
    .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
    .output();
  match output {
    Ok(out) => {
      let text = String::from_utf8_lossy(&out.stdout);
      // A matching row starts with "\"Image Name\",\"<pid>\",...
      text.lines().any(|line| {
        line
          .split(',')
          .nth(1)
          .map(|field| field.trim().trim_matches('"') == pid.to_string())
          .unwrap_or(false)
      })
    }
    // If tasklist is unavailable, assume alive (do not displace a lock).
    Err(_) => true,
  }
}

#[cfg(not(any(unix, windows)))]
fn process_is_alive(_pid: u32) -> bool {
  true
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
    drop(third);
    std::fs::remove_dir_all(&dir).ok();
  }

  #[test]
  fn stale_lock_is_reclaimed() {
    let dir = std::env::temp_dir().join(format!("dockyrs-lock-stale-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("dockyrs.lock");
    // A PID that cannot exist: larger than any OS pid limit.
    std::fs::write(&path, "2147483647\n").unwrap();
    assert!(
      !super::process_is_alive(2147483647),
      "the probe PID should not be alive"
    );
    let lock = InstanceLock::acquire(&path).unwrap();
    assert!(lock.is_some(), "a stale lock should be reclaimed");
    drop(lock);
    std::fs::remove_dir_all(&dir).ok();
  }

  #[test]
  fn a_live_pid_is_not_stale() {
    let dir = std::env::temp_dir().join(format!("dockyrs-lock-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("dockyrs.lock");
    // Our own PID is alive: the lock must be treated as held.
    std::fs::write(&path, format!("{}\n", std::process::id())).unwrap();
    let lock = InstanceLock::acquire(&path).unwrap();
    assert!(
      lock.is_none(),
      "a lock held by a live PID must not be stolen"
    );
    std::fs::remove_dir_all(&dir).ok();
  }
}
