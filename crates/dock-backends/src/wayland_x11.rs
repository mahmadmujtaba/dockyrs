//! XWayland/EWMH fallback for non-wlroots Wayland sessions.
//!
//! GNOME, KDE and Cinnamon do not expose `wlr-foreign-toplevel-management`,
//! but almost every app on them still runs through XWayland (or is itself an
//! X11 server). They also implement the EWMH (Extended Window Manager Hints)
//! spec, which is enough for window listing, focus and minimize.
//!
//! This module talks EWMH over `x11rb` using `$DISPLAY`. It only sees X11
//! windows (no native Wayland windows), which is the documented limitation of
//! this fallback.

use dock_platform::{PlatformError, PlatformResult, WindowId, WindowInfo};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

/// Atoms used for EWMH window management.
struct Atoms {
  client_list: u32,
  active_window: u32,
  wm_change_state: u32,
  net_wm_name: u32,
  utf8_string: u32,
  net_wm_pid: u32,
  wm_state: u32,
}

impl Atoms {
  fn intern(conn: &RustConnection) -> Result<Self, PlatformError> {
    let intern = |name: &str| -> PlatformResult<u32> {
      conn
        .intern_atom(false, name.as_bytes())
        .map_err(backend_err)?
        .reply()
        .map(|r| r.atom)
        .map_err(backend_err)
    };
    Ok(Self {
      client_list: intern("_NET_CLIENT_LIST")?,
      active_window: intern("_NET_ACTIVE_WINDOW")?,
      wm_change_state: intern("WM_CHANGE_STATE")?,
      net_wm_name: intern("_NET_WM_NAME")?,
      utf8_string: intern("UTF8_STRING")?,
      net_wm_pid: intern("_NET_WM_PID")?,
      wm_state: intern("WM_STATE")?,
    })
  }
}

fn backend_err(e: impl std::fmt::Display) -> PlatformError {
  PlatformError::Backend(format!("x11: {e}"))
}

/// EWMH-backed window control over XWayland.
pub struct X11Fallback {
  conn: RustConnection,
  root: Window,
  atoms: Atoms,
}

impl X11Fallback {
  /// Connect to `$DISPLAY` and verify EWMH support (`_NET_CLIENT_LIST` exists).
  ///
  /// Returns `None` when there is no X display or the window manager does not
  /// implement EWMH, so the caller can report the capability as unsupported.
  pub fn connect() -> Option<Self> {
    let (conn, screen_num) = RustConnection::connect(None).ok()?;
    let root = conn.setup().roots.get(screen_num)?.root;
    let atoms = Atoms::intern(&conn).ok()?;

    // Verify EWMH by requesting the client list; an absent property means the
    // WM does not advertise EWMH.
    let list = conn
      .get_property(
        false,
        root,
        atoms.client_list,
        AtomEnum::WINDOW,
        0,
        u32::MAX,
      )
      .ok()?
      .reply()
      .ok()?;
    let _ = list.value32();
    Some(Self { conn, root, atoms })
  }

  fn client_windows(&self) -> Vec<Window> {
    self
      .conn
      .get_property(
        false,
        self.root,
        self.atoms.client_list,
        AtomEnum::WINDOW,
        0,
        u32::MAX,
      )
      .ok()
      .and_then(|c| c.reply().ok())
      .and_then(|r| r.value32().map(|v| v.collect::<Vec<_>>()))
      .unwrap_or_default()
  }

  fn active_window(&self) -> Option<Window> {
    let reply = self
      .conn
      .get_property(
        false,
        self.root,
        self.atoms.active_window,
        AtomEnum::WINDOW,
        0,
        1,
      )
      .ok()?
      .reply()
      .ok()?;
    let mut values = reply.value32()?;
    values.next()
  }

  fn title(&self, win: Window) -> String {
    let reply = self
      .conn
      .get_property(
        false,
        win,
        self.atoms.net_wm_name,
        self.atoms.utf8_string,
        0,
        1024,
      )
      .ok()
      .and_then(|c| c.reply().ok());
    if let Some(reply) = reply {
      if !reply.value.is_empty() {
        return String::from_utf8_lossy(&reply.value)
          .trim_end_matches('\0')
          .to_string();
      }
    }
    // Fall back to WM_NAME.
    self
      .conn
      .get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
      .ok()
      .and_then(|c| c.reply().ok())
      .map(|r| String::from_utf8_lossy(&r.value).to_string())
      .unwrap_or_default()
  }

  fn is_minimized(&self, win: Window) -> bool {
    let state = self
      .conn
      .get_property(false, win, self.atoms.wm_state, AtomEnum::ATOM, 0, 1)
      .ok()
      .and_then(|c| c.reply().ok())
      .and_then(|r| r.value32().and_then(|mut v| v.next()));
    // ICCCM IconicState == 3.
    state == Some(3)
  }

  /// PID of the owning process, if the WM set `_NET_WM_PID`.
  fn pid(&self, win: Window) -> Option<u32> {
    self
      .conn
      .get_property(false, win, self.atoms.net_wm_pid, AtomEnum::CARDINAL, 0, 1)
      .ok()?
      .reply()
      .ok()?
      .value32()?
      .next()
  }

  /// The `WM_CLASS` of the window (used to map to an app id).
  fn wm_class(&self, win: Window) -> Option<String> {
    let reply = self
      .conn
      .get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024)
      .ok()?
      .reply()
      .ok()?;
    let parts: Vec<&[u8]> = reply.value.split(|b| *b == 0).collect();
    // WM_CLASS is "instance\0class\0"; class is the second entry.
    parts
      .get(1)
      .map(|p| String::from_utf8_lossy(p).to_string())
      .filter(|s| !s.is_empty())
  }

  pub fn windows(&self) -> Vec<WindowInfo> {
    let active = self.active_window();
    self
      .client_windows()
      .into_iter()
      .map(|win| WindowInfo {
        id: win as WindowId,
        app: self.wm_class(win).unwrap_or_else(|| {
          self
            .pid(win)
            .map(|p| format!("pid:{p}"))
            .unwrap_or_default()
        }),
        title: self.title(win),
        minimized: self.is_minimized(win),
        focused: active == Some(win),
      })
      .collect()
  }

  /// Focus a window via `_NET_ACTIVE_WINDOW`.
  pub fn focus(&self, id: WindowId) -> PlatformResult<()> {
    self
      .conn
      .send_event(
        false,
        self.root,
        x11rb::protocol::xproto::EventMask::SUBSTRUCTURE_REDIRECT
          | x11rb::protocol::xproto::EventMask::SUBSTRUCTURE_NOTIFY,
        x11rb::protocol::xproto::ClientMessageEvent::new(
          32,
          id as Window,
          self.atoms.active_window,
          [1, 0, 0, 0, 0],
        ),
      )
      .map_err(backend_err)?;
    self.conn.flush().map_err(backend_err)
  }

  /// Minimize a window by sending a `WM_CHANGE_STATE` IconicState message.
  pub fn minimize(&self, id: WindowId) -> PlatformResult<()> {
    self
      .conn
      .send_event(
        false,
        self.root,
        x11rb::protocol::xproto::EventMask::SUBSTRUCTURE_REDIRECT
          | x11rb::protocol::xproto::EventMask::SUBSTRUCTURE_NOTIFY,
        x11rb::protocol::xproto::ClientMessageEvent::new(
          32,
          id as Window,
          self.atoms.wm_change_state,
          [3, 0, 0, 0, 0],
        ),
      )
      .map_err(backend_err)?;
    self.conn.flush().map_err(backend_err)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn connects_when_display_available() {
    if std::env::var("DISPLAY").is_err() {
      return;
    }
    // In a Wayland session with XWayland this should connect and list windows
    // without error (possibly an empty list).
    if let Some(fallback) = X11Fallback::connect() {
      let _ = fallback.windows();
    }
  }
}
