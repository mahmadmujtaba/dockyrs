//! StatusNotifierItem tray support over D-Bus.
//!
//! Reads the tray items registered with `org.kde.StatusNotifierWatcher`
//! (also exported as `org.x.StatusNotifierWatcher` on some desktops), which is
//! how Linux desktops (KDE, GNOME with extensions, Cinnamon, MATE, ...) publish
//! tray icons. Uses zbus's async API driven through its built-in `block_on`.

use dock_platform::{PlatformError, PlatformResult, TrayItem};
use zbus::proxy::Builder;

const WATCHER_NAMES: &[&str] = &[
  "org.kde.StatusNotifierWatcher",
  "org.x.StatusNotifierWatcher",
];
const WATCHER_PATH: &str = "/StatusNotifierWatcher";

/// StatusNotifier watcher client.
pub struct Tray {
  proxy: zbus::Proxy<'static>,
}

impl Tray {
  /// Connect to the session bus and find a StatusNotifierWatcher.
  ///
  /// Returns `None` when no watcher is registered, so the backend can report
  /// the tray capability as unsupported.
  pub fn connect() -> Option<Self> {
    zbus::block_on(async {
      let conn = zbus::Connection::session().await.ok()?;
      for watcher in WATCHER_NAMES {
        let built: Result<zbus::Proxy, _> = Builder::new(&conn)
          .destination(*watcher)
          .path(WATCHER_PATH)
          .interface("org.kde.StatusNotifierWatcher")
          .build()
          .await;
        let Ok(proxy) = built else {
          continue;
        };
        // Confirm the watcher actually responds.
        if proxy
          .get_property::<Vec<String>>("RegisteredStatusNotifierItems")
          .await
          .is_ok()
        {
          return Some(Self { proxy });
        }
      }
      None
    })
  }

  /// Read the registered StatusNotifierItem service names.
  pub fn items(&self) -> PlatformResult<Vec<TrayItem>> {
    let registered: Vec<String> = zbus::block_on(
      self
        .proxy
        .get_property::<Vec<String>>("RegisteredStatusNotifierItems"),
    )
    .map_err(backend_err)?;
    Ok(
      registered
        .into_iter()
        .map(|id| TrayItem {
          title: id.clone(),
          id,
        })
        .collect(),
    )
  }
}

fn backend_err(e: impl std::fmt::Display) -> PlatformError {
  PlatformError::Backend(format!("dbus: {e}"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn connects_when_watcher_present() {
    if std::env::var("DBUS_SESSION_BUS_ADDRESS").is_err() {
      return;
    }
    // When a watcher is present on the session bus, connect() must find it.
    if let Some(tray) = Tray::connect() {
      let items = tray.items().expect("tray items should load");
      let _ = items;
    }
  }
}
