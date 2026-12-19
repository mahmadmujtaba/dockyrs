//! Global hotkeys over X11 (`XGrabKey`).
//!
//! X11 supports real global hotkeys. This module grabs a key combination on the
//! root window through its own connection and runs a thread that translates
//! `KeyPress` events into `WindowEvent::HotkeyPressed(action)`.

use dock_platform::{EventSender, Hotkey, PlatformError, PlatformResult, WindowEvent};
use std::thread;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, Keycode, ModMask, Window};
use x11rb::rust_connection::RustConnection;

const MOD_SHIFT: u16 = 1 << 0;
const MOD_LOCK: u16 = 1 << 1;
const MOD_CONTROL: u16 = 1 << 2;
const MOD_MOD1: u16 = 1 << 3;
const MOD_MOD2: u16 = 1 << 4;
const MOD_MOD4: u16 = 1 << 6;

/// A parsed hotkey string (`"Ctrl+Alt+T"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
  pub mods: u16,
  pub key: String,
}

/// Parse a hotkey such as `"Ctrl+Alt+T"`, `"Super+Space"`, `"Alt+F1"`.
pub fn parse_hotkey(keys: &str) -> Option<ParsedHotkey> {
  let mut mods = 0u16;
  let mut key: Option<String> = None;
  for part in keys.split('+').map(|p| p.trim()) {
    if part.is_empty() {
      continue;
    }
    match part.to_lowercase().as_str() {
      "ctrl" | "control" => mods |= MOD_CONTROL,
      "alt" => mods |= MOD_MOD1,
      "shift" => mods |= MOD_SHIFT,
      "super" | "meta" | "win" | "mod4" => mods |= MOD_MOD4,
      _ => {
        if key.is_some() {
          return None; // more than one non-modifier key
        }
        key = Some(part.to_string());
      }
    }
  }
  Some(ParsedHotkey { mods, key: key? })
}

/// Translate an X11 keysym name to a keysym value, then to a keycode using the
/// server's keyboard mapping. Covers common keys without needing libX11.
fn keycode_for(conn: &RustConnection, key: &str) -> Option<Keycode> {
  let keysym = keysym_from_name(key)?;

  // Scan the keyboard mapping: min_keycode..=max_keycode, keysyms_per_keycode.
  let setup = conn.setup();
  let min = setup.min_keycode;
  let max = setup.max_keycode;
  let reply = conn
    .get_keyboard_mapping(min, max - min + 1)
    .ok()?
    .reply()
    .ok()?;
  let per = reply.keysyms_per_keycode as usize;
  if per == 0 {
    return None;
  }
  for (i, chunk) in reply.keysyms.chunks(per).enumerate() {
    // The first column is the unshifted key.
    if chunk.first().copied() == Some(keysym) {
      return Some(min + i as u8);
    }
  }
  None
}

/// Minimal keysym table for common hotkey keys.
fn keysym_from_name(key: &str) -> Option<u32> {
  let lower = key.to_lowercase();
  let single = match lower.as_str() {
    "space" => Some(0x20),
    "return" | "enter" => Some(0xff0d),
    "tab" => Some(0xff09),
    "escape" | "esc" => Some(0xff1b),
    "backspace" => Some(0xff08),
    "delete" | "del" => Some(0xffff),
    "home" => Some(0xff50),
    "end" => Some(0xff57),
    "pageup" => Some(0xff55),
    "pagedown" => Some(0xff56),
    "up" => Some(0xff52),
    "down" => Some(0xff54),
    "left" => Some(0xff51),
    "right" => Some(0xff53),
    _ => None,
  };
  if let Some(v) = single {
    return Some(v);
  }
  // Function keys F1..F12.
  if let Some(num) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
    if (1..=12).contains(&num) {
      return Some(0xffbe + (num - 1));
    }
  }
  // Single printable ASCII character (Latin-1 keysym == codepoint).
  let mut chars = key.chars();
  if let (Some(c), None) = (chars.next(), chars.next()) {
    if c.is_ascii_graphic() {
      let lower = c.to_ascii_lowercase();
      return Some(lower as u32);
    }
  }
  None
}

/// Grab a parsed hotkey on the root window, ignoring Caps/Num lock state.
fn grab(conn: &RustConnection, root: Window, hotkey: &ParsedHotkey) -> PlatformResult<Keycode> {
  let keycode = keycode_for(conn, &hotkey.key)
    .ok_or_else(|| PlatformError::Backend(format!("unknown key: {}", hotkey.key)))?;

  // Grab with the base modifiers and with common lock modifiers so the hotkey
  // still fires when Caps Lock / Num Lock is on.
  let lock_masks = [0u16, MOD_LOCK, MOD_MOD2, MOD_LOCK | MOD_MOD2];
  for extra in lock_masks {
    conn
      .grab_key(
        false,
        root,
        ModMask::from(hotkey.mods | extra),
        keycode,
        GrabMode::ASYNC,
        GrabMode::ASYNC,
      )
      .map_err(|e| PlatformError::Backend(format!("grab_key: {e}")))?;
  }
  conn
    .flush()
    .map_err(|e| PlatformError::Backend(format!("flush: {e}")))?;
  Ok(keycode)
}

/// A handle to the hotkey thread.
pub struct HotkeyManager {
  stop_tx: std::sync::mpsc::Sender<()>,
}

impl HotkeyManager {
  /// Connect to X11 and grab the given hotkeys.
  pub fn start(hotkeys: &[Hotkey], events: EventSender) -> PlatformResult<Self> {
    let (conn, screen_num) = RustConnection::connect(None)
      .map_err(|e| PlatformError::Backend(format!("x11 connect: {e}")))?;
    let root = conn
      .setup()
      .roots
      .get(screen_num)
      .ok_or_else(|| PlatformError::Backend("no X11 screen".to_string()))?
      .root;

    // Map grabbed keycode+mods back to the action name for event delivery.
    let mut bindings: Vec<(Keycode, u16, String)> = Vec::new();
    for hk in hotkeys {
      let parsed = parse_hotkey(&hk.keys)
        .ok_or_else(|| PlatformError::Backend(format!("invalid hotkey: {}", hk.keys)))?;
      let keycode = grab(&conn, root, &parsed)?;
      bindings.push((keycode, parsed.mods, hk.action.clone()));
    }

    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
    let events2 = events.clone();
    thread::Builder::new()
      .name("dockyrs-x11-hotkeys".to_string())
      .spawn(move || run(conn, bindings, events2, stop_rx))
      .map_err(|e| PlatformError::Backend(format!("hotkey thread: {e}")))?;

    Ok(Self { stop_tx })
  }

  /// Signal the hotkey thread to stop (drops its grabs on exit).
  pub fn stop(&self) {
    let _ = self.stop_tx.send(());
  }
}

fn run(
  conn: RustConnection,
  bindings: Vec<(Keycode, u16, String)>,
  events: EventSender,
  stop_rx: std::sync::mpsc::Receiver<()>,
) {
  conn.flush().ok();
  loop {
    if stop_rx.try_recv().is_ok() {
      break;
    }
    match conn.poll_for_event() {
      Ok(Some(x11rb::protocol::Event::KeyPress(ev))) => {
        let mods = (u16::from(ev.state)) & !(MOD_LOCK | MOD_MOD2);
        if let Some((_, _, action)) = bindings
          .iter()
          .find(|(kc, m, _)| *kc == ev.detail && *m == mods)
        {
          events.send(WindowEvent::HotkeyPressed(action.clone()));
        }
      }
      Ok(_) => {
        // No event ready; sleep briefly so the stop signal is noticed.
        thread::sleep(std::time::Duration::from_millis(50));
      }
      Err(_) => break,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_hotkeys() {
    let hk = parse_hotkey("Ctrl+Alt+T").unwrap();
    assert_eq!(hk.mods, MOD_CONTROL | MOD_MOD1);
    assert_eq!(hk.key, "T");
    assert!(parse_hotkey("Ctrl+").is_none());
    assert!(parse_hotkey("Ctrl+A+B").is_none());
  }

  #[test]
  fn keysyms_for_common_keys() {
    assert_eq!(keysym_from_name("Space"), Some(0x20));
    assert_eq!(keysym_from_name("F5"), Some(0xffbe + 4));
    assert_eq!(keysym_from_name("t"), Some(b't' as u32));
  }
}
