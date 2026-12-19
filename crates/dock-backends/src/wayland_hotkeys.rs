//! Global hotkeys on Wayland via the `org.freedesktop.portal.GlobalShortcuts`
//! portal.
//!
//! Portable Wayland hotkey mechanism: the portal asks the desktop to bind
//! shortcuts and emits `Activated` when one is pressed. Available on GNOME and
//! KDE; desktops whose portal backend lacks it (e.g. Cinnamon/xapp) report
//! `Unsupported`.
//!
//! Flow:
//! 1. `CreateSession(options)` -> a `Request` object
//! 2. wait for `Request.Response` -> `results["session_handle"]`
//! 3. `BindShortcuts(session, shortcuts, "", {})` -> another `Request`
//! 4. subscribe to `Activated(session, shortcut_id, timestamp, options)`

use dock_platform::{EventSender, Hotkey, PlatformError, PlatformResult, WindowEvent};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::thread;
use zbus::proxy::Builder;
use zbus::zvariant::{OwnedVariant, Variant};
use zbus::OwnedObjectPath;

const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const GLOBAL_SHORTCUTS_IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";

/// A portal GlobalShortcuts client.
pub struct PortalHotkeys {
  conn: zbus::Connection,
}

impl PortalHotkeys {
  /// Probe for the portal interface. Returns `None` when the session's portal
  /// does not expose `GlobalShortcuts`.
  pub fn probe() -> Option<Self> {
    zbus::block_on(async {
      let conn = zbus::Connection::session().await.ok()?;
      let proxy: zbus::Proxy = Builder::new(&conn)
        .destination(PORTAL_DEST)
        .path(PORTAL_PATH)
        .interface(GLOBAL_SHORTCUTS_IFACE)
        .build()
        .await
        .ok()?;
      // The interface exists only if its `version` property reads.
      proxy.get_property::<u32>("version").await.ok()?;
      Some(Self { conn })
    })
  }

  /// Bind the hotkeys and spawn a listener turning `Activated` signals into
  /// `WindowEvent::HotkeyPressed(action)`.
  pub fn register(&self, hotkeys: &[Hotkey], events: EventSender) -> PlatformResult<()> {
    // Map portal shortcut ids to action names.
    let mut id_to_action: HashMap<String, String> = HashMap::new();
    let mut shortcuts: Vec<(String, HashMap<String, Variant<'static>>)> = Vec::new();
    for (i, hk) in hotkeys.iter().enumerate() {
      let id = format!("dockyrs-{i}");
      id_to_action.insert(id.clone(), hk.action.clone());
      let mut desc = HashMap::new();
      desc.insert("description".to_string(), Variant::from(hk.action.clone()));
      desc.insert(
        "preferred_trigger".to_string(),
        Variant::from(hk.keys.clone()),
      );
      shortcuts.push((id, desc));
    }

    let conn = self.conn.clone();
    thread::Builder::new()
      .name("dockyrs-portal-hotkeys".to_string())
      .spawn(move || {
        if let Err(e) = run(&conn, shortcuts, id_to_action, events) {
          eprintln!("portal hotkeys stopped: {e}");
        }
      })
      .map_err(|e| PlatformError::Backend(format!("hotkey thread: {e}")))?;
    Ok(())
  }
}

fn backend_err(e: impl std::fmt::Display) -> PlatformError {
  PlatformError::Backend(format!("portal: {e}"))
}

fn portal_proxy(conn: &zbus::Connection) -> Result<zbus::Proxy<'static>, PlatformError> {
  zbus::block_on(async {
    let proxy: zbus::Proxy = Builder::new(conn)
      .destination(PORTAL_DEST)
      .path(PORTAL_PATH)
      .interface(GLOBAL_SHORTCUTS_IFACE)
      .build()
      .await
      .map_err(backend_err)?;
    Ok(proxy)
  })
}

fn run(
  conn: &zbus::Connection,
  shortcuts: Vec<(String, HashMap<String, Variant<'static>>)>,
  id_to_action: HashMap<String, String>,
  events: EventSender,
) -> Result<(), String> {
  let portal = portal_proxy(conn).map_err(|e| e.to_string())?;

  // 1. CreateSession -> request path, then wait for its Response.
  let session = zbus::block_on(async {
    let opts: HashMap<&str, Variant<'static>> = HashMap::new();
    let req: OwnedObjectPath = portal
      .call_method("CreateSession", &(&opts,))
      .await
      .map_err(|e| format!("CreateSession: {e}"))?
      .body()
      .deserialize()
      .map_err(|e| format!("deserialize: {e}"))?;
    let results = wait_response(conn, &req).await?;
    let handle: OwnedObjectPath = results
      .iter()
      .find(|(k, _)| k.as_str() == "session_handle")
      .and_then(|(_, v)| OwnedObjectPath::try_from(v.try_clone().ok()?).ok())
      .ok_or_else(|| "no session_handle in response".to_string())?;
    Ok::<_, String>(handle)
  })?;

  // 2. BindShortcuts(session, shortcuts, parent, options) -> request, wait.
  zbus::block_on(async {
    let parent: &str = "";
    let opts: HashMap<&str, Variant<'static>> = HashMap::new();
    let req: OwnedObjectPath = portal
      .call_method("BindShortcuts", &(&session, &shortcuts, parent, &opts))
      .await
      .map_err(|e| format!("BindShortcuts: {e}"))?
      .body()
      .deserialize()
      .map_err(|e| format!("deserialize: {e}"))?;
    wait_response(conn, &req).await.map(|_| ())
  })?;

  // 3. Listen for Activated(session, shortcut_id, timestamp, options).
  let mut signal = zbus::block_on(portal.receive_signal("Activated"))
    .map_err(|e| format!("receive_signal: {e}"))?;

  zbus::block_on(async {
    while let Some(msg) = signal.next().await {
      // Body: (session_handle, shortcut_id, timestamp, options)
      let body = msg.body();
      let (_session, shortcut_id, _ts, _opts): (
        OwnedObjectPath,
        String,
        u64,
        HashMap<String, OwnedVariant>,
      ) = body
        .deserialize()
        .map_err(|e| format!("Activated body: {e}"))?;
      if let Some(action) = id_to_action.get(&shortcut_id) {
        events.send(WindowEvent::HotkeyPressed(action.clone()));
      }
    }
    Ok::<_, String>(())
  })?;
  Ok(())
}

/// Wait for a portal `Request`'s `Response` signal and return its results map.
async fn wait_response(
  conn: &zbus::Connection,
  request: &OwnedObjectPath,
) -> Result<HashMap<String, OwnedVariant>, String> {
  let req_proxy: zbus::Proxy = Builder::new(conn)
    .destination(PORTAL_DEST)
    .path(request.as_str())
    .interface(REQUEST_IFACE)
    .build()
    .await
    .map_err(|e| e.to_string())?;
  let mut stream = req_proxy
    .receive_signal("Response")
    .await
    .map_err(|e| e.to_string())?;
  let msg = stream
    .next()
    .await
    .ok_or_else(|| "no Response signal".to_string())?;
  // Body: (response: u, results: a{sv})
  let (code, results): (u32, HashMap<String, OwnedVariant>) = msg
    .body()
    .deserialize()
    .map_err(|e| format!("Response body: {e}"))?;
  if code != 0 {
    return Err(format!("portal request failed with code {code}"));
  }
  Ok(results)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn probe_is_safe() {
    // Probing must not panic whether or not the portal is present.
    let _ = PortalHotkeys::probe();
  }
}
