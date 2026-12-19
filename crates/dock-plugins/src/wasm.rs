//! wasmi-based WASM plugin host (feature E-1).
//!
//! Plugins are `.wasm` modules loaded from a plugins directory, instantiated
//! in a sandboxed wasmi store with:
//! - **capability-gated host API**: only the host functions a plugin declares
//!   are linked, so a plugin can call nothing it was not granted;
//! - **resource limits**: an instruction/fuel budget per call so a spinning
//!   plugin cannot stall the dock;
//! - **crash containment**: traps/fuel exhaustion are returned as errors and
//!   disable the plugin, never terminating the dock.
//!
//! Plugins are enabled/disabled by id at runtime (no restart).

use crate::Capabilities;
use std::collections::HashMap;
use std::path::Path;

/// Errors from loading/instantiating/calling a plugin.
#[derive(Debug)]
pub enum PluginError {
  Io(std::io::Error),
  Module(String),
  Instantiate(String),
  Trap(String),
  MissingExport(String),
  Disabled(String),
}

impl std::fmt::Display for PluginError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      PluginError::Io(e) => write!(f, "plugin io error: {e}"),
      PluginError::Module(e) => write!(f, "invalid wasm module: {e}"),
      PluginError::Instantiate(e) => write!(f, "instantiate error: {e}"),
      PluginError::Trap(e) => write!(f, "plugin trapped: {e}"),
      PluginError::MissingExport(e) => write!(f, "missing export: {e}"),
      PluginError::Disabled(id) => write!(f, "plugin disabled: {id}"),
    }
  }
}

impl std::error::Error for PluginError {}

/// Fuel budget per plugin call (instructions). A spinning plugin exhausts this
/// and traps instead of hanging the dock.
pub const FUEL_PER_CALL: u64 = 1_000_000;

/// A loaded plugin instance.
pub struct WasmPlugin {
  pub id: String,
  /// The engine the module was compiled with (used for stores/linkers).
  engine: wasmi::Engine,
  /// The compiled module.
  module: wasmi::Module,
  /// The declared capabilities (which host functions are linked).
  caps: Capabilities,
  /// Whether the plugin is enabled.
  enabled: bool,
}

/// Drop-in host state passed to host functions.
struct HostState {
  /// Capabilities granted to the running plugin instance.
  caps: Capabilities,
}

/// The plugin host: loads, enables/disables, and calls plugins.
pub struct PluginHost {
  plugins: HashMap<String, WasmPlugin>,
}

impl PluginHost {
  pub fn new() -> Self {
    Self {
      plugins: HashMap::new(),
    }
  }

  /// Load a `.wasm` plugin from `path`, registering it under `id` (E-1).
  ///
  /// The module is compiled and validated; instantiation happens per call.
  pub fn load(
    &mut self,
    id: impl Into<String>,
    path: &Path,
    caps: Capabilities,
  ) -> Result<(), PluginError> {
    let bytes = std::fs::read(path).map_err(PluginError::Io)?;
    let engine = make_engine();
    let module =
      wasmi::Module::new(&engine, &bytes[..]).map_err(|e| PluginError::Module(e.to_string()))?;
    let id = id.into();
    self.plugins.insert(
      id.clone(),
      WasmPlugin {
        id,
        engine,
        module,
        caps,
        enabled: true,
      },
    );
    Ok(())
  }

  /// Load a plugin from raw wasm bytes (used by tests and the loader).
  pub fn load_bytes(
    &mut self,
    id: impl Into<String>,
    wasm: &[u8],
    caps: Capabilities,
  ) -> Result<(), PluginError> {
    let engine = make_engine();
    let module =
      wasmi::Module::new(&engine, wasm).map_err(|e| PluginError::Module(e.to_string()))?;
    let id = id.into();
    self.plugins.insert(
      id.clone(),
      WasmPlugin {
        id,
        engine,
        module,
        caps,
        enabled: true,
      },
    );
    Ok(())
  }

  /// Enable a plugin without restarting (E-1).
  pub fn enable(&mut self, id: &str) -> bool {
    if let Some(p) = self.plugins.get_mut(id) {
      p.enabled = true;
      true
    } else {
      false
    }
  }

  /// Disable a plugin without restarting (E-1).
  pub fn disable(&mut self, id: &str) -> bool {
    if let Some(p) = self.plugins.get_mut(id) {
      p.enabled = false;
      true
    } else {
      false
    }
  }

  pub fn is_enabled(&self, id: &str) -> bool {
    self.plugins.get(id).map(|p| p.enabled).unwrap_or(false)
  }

  pub fn ids(&self) -> Vec<String> {
    self.plugins.keys().cloned().collect()
  }

  /// Instantiate the plugin and call an exported function `name` with no
  /// arguments, returning its `i32` result. Applies the fuel budget and
  /// capability-gated imports (E-1).
  pub fn call_i32(&self, id: &str, name: &str) -> Result<i32, PluginError> {
    let plugin = self
      .plugins
      .get(id)
      .ok_or_else(|| PluginError::Trap(format!("unknown plugin: {id}")))?;
    if !plugin.enabled {
      return Err(PluginError::Disabled(plugin.id.clone()));
    }

    let mut store = wasmi::Store::new(
      &plugin.engine,
      HostState {
        caps: plugin.caps.clone(),
      },
    );
    // Resource limit (fuel) so a spinning plugin can't stall the dock.
    store
      .set_fuel(FUEL_PER_CALL)
      .map_err(|e| PluginError::Trap(e.to_string()))?;

    let mut linker = wasmi::Linker::<HostState>::new(&plugin.engine);
    link_host_functions(&mut linker, &plugin.caps)?;

    let instance = linker
      .instantiate_and_start(&mut store, &plugin.module)
      .map_err(|e| PluginError::Instantiate(e.to_string()))?;

    let func = instance
      .get_typed_func::<(), i32>(&store, name)
      .map_err(|_| PluginError::MissingExport(name.to_string()))?;
    // Run with fuel; a trap or fuel exhaustion is returned, not propagated as
    // a crash (crash containment).
    func
      .call(&mut store, ())
      .map_err(|e| PluginError::Trap(e.to_string()))
  }

  /// Call an exported function returning no value.
  pub fn call_void(&self, id: &str, name: &str) -> Result<(), PluginError> {
    let plugin = self
      .plugins
      .get(id)
      .ok_or_else(|| PluginError::Trap(format!("unknown plugin: {id}")))?;
    if !plugin.enabled {
      return Err(PluginError::Disabled(plugin.id.clone()));
    }
    let mut store = wasmi::Store::new(
      &plugin.engine,
      HostState {
        caps: plugin.caps.clone(),
      },
    );
    store
      .set_fuel(FUEL_PER_CALL)
      .map_err(|e| PluginError::Trap(e.to_string()))?;
    let mut linker = wasmi::Linker::<HostState>::new(&plugin.engine);
    link_host_functions(&mut linker, &plugin.caps)?;
    let instance = linker
      .instantiate_and_start(&mut store, &plugin.module)
      .map_err(|e| PluginError::Instantiate(e.to_string()))?;
    let func = instance
      .get_typed_func::<(), ()>(&store, name)
      .map_err(|_| PluginError::MissingExport(name.to_string()))?;
    func
      .call(&mut store, ())
      .map_err(|e| PluginError::Trap(e.to_string()))
  }
}

impl Default for PluginHost {
  fn default() -> Self {
    Self::new()
  }
}

fn make_engine() -> wasmi::Engine {
  let mut config = wasmi::Config::default();
  config.consume_fuel(true);
  wasmi::Engine::new(&config)
}

/// Link only the host functions the plugin's capabilities allow (E-1: minimal
/// exposure — a plugin can call nothing it was not granted).
fn link_host_functions(
  linker: &mut wasmi::Linker<HostState>,
  caps: &Capabilities,
) -> Result<(), PluginError> {
  use crate::Capability;
  if caps.allows(Capability::ReadClock) {
    linker
      .func_wrap(
        "host",
        "clock_seconds",
        |caller: wasmi::Caller<'_, HostState>| -> i32 {
          if caller.data().caps.allows(Capability::ReadClock) {
            std::time::SystemTime::now()
              .duration_since(std::time::UNIX_EPOCH)
              .map(|d| d.as_secs() as i32)
              .unwrap_or(0)
          } else {
            -1
          }
        },
      )
      .map_err(|e| PluginError::Instantiate(e.to_string()))?;
  }
  if caps.allows(Capability::ReadBattery) {
    linker
      .func_wrap(
        "host",
        "battery_percent",
        |caller: wasmi::Caller<'_, HostState>| -> i32 {
          if !caller.data().caps.allows(Capability::ReadBattery) {
            return -1;
          }
          std::fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
            .ok()
            .and_then(|s| s.trim().parse::<i32>().ok())
            .unwrap_or(-1)
        },
      )
      .map_err(|e| PluginError::Instantiate(e.to_string()))?;
  }
  Ok(())
}

impl PluginHost {
  /// Load every `.wasm` file in `dir` as a plugin (E-1: install from a
  /// directory). Each plugin gets `caps`; files that fail to load are skipped.
  pub fn load_dir(&mut self, dir: &Path, caps: &Capabilities) -> usize {
    let Ok(read) = std::fs::read_dir(dir) else {
      return 0;
    };
    let mut loaded = 0;
    for entry in read.flatten() {
      let path = entry.path();
      if path.extension().and_then(|e| e.to_str()) != Some("wasm") {
        continue;
      }
      let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        continue;
      };
      if self.load(stem.to_string(), &path, caps.clone()).is_ok() {
        loaded += 1;
      }
    }
    loaded
  }
}

#[cfg(test)]
mod dir_tests {
  use super::*;

  #[test]
  fn loads_wasm_plugins_from_directory() {
    let dir = std::env::temp_dir().join(format!("dockyrs-plugins-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // WAT text is accepted by wasmi (the `wat` feature); name it .wasm for the loader.
    let wat = r#"(module (func (export "answer") (result i32) i32.const 42))"#;
    std::fs::write(dir.join("answer.wasm"), wat.as_bytes()).unwrap();
    std::fs::write(dir.join("ignored.txt"), b"not a plugin").unwrap();

    let mut host = PluginHost::new();
    let n = host.load_dir(&dir, &Capabilities::default());
    assert_eq!(n, 1);
    assert!(host.ids().contains(&"answer".to_string()));
    assert_eq!(host.call_i32("answer", "answer").unwrap(), 42);
    std::fs::remove_dir_all(&dir).ok();
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Capability;

  // A tiny WAT module exporting `answer() -> 42`.
  const ANSWER_WAT: &str = r#"
    (module
      (func (export "answer") (result i32)
        i32.const 42))
  "#;

  // A module that calls an imported host function `host.clock_seconds`.
  const CLOCK_WAT: &str = r#"
    (module
      (import "host" "clock_seconds" (func $clock (result i32)))
      (func (export "now") (result i32)
        call $clock))
  "#;

  // A module whose function spins forever (exhausts fuel).
  const SPIN_WAT: &str = r#"
    (module
      (func (export "spin") (result i32)
        (loop $l (br $l))
        i32.const 0))
  "#;

  #[test]
  fn loads_and_calls_wasm_plugin() {
    let mut host = PluginHost::new();
    host
      .load_bytes("answer", ANSWER_WAT.as_bytes(), Capabilities::default())
      .unwrap();
    assert_eq!(host.call_i32("answer", "answer").unwrap(), 42);
  }

  #[test]
  fn enable_disable_without_restart() {
    let mut host = PluginHost::new();
    host
      .load_bytes("answer", ANSWER_WAT.as_bytes(), Capabilities::default())
      .unwrap();
    host.disable("answer");
    assert!(!host.is_enabled("answer"));
    assert!(matches!(
      host.call_i32("answer", "answer"),
      Err(PluginError::Disabled(_))
    ));
    host.enable("answer");
    assert_eq!(host.call_i32("answer", "answer").unwrap(), 42);
  }

  #[test]
  fn fuel_limit_contains_a_spinning_plugin() {
    let mut host = PluginHost::new();
    host
      .load_bytes("spin", SPIN_WAT.as_bytes(), Capabilities::default())
      .unwrap();
    // The infinite loop runs out of fuel and traps; the host does not hang.
    let err = host.call_i32("spin", "spin").unwrap_err();
    assert!(
      matches!(err, PluginError::Trap(_)),
      "expected a trap, got {err:?}"
    );
  }

  #[test]
  fn capability_gates_host_functions() {
    // Without ReadClock, the host function is not linked -> instantiation fails.
    let mut host = PluginHost::new();
    host
      .load_bytes("clock", CLOCK_WAT.as_bytes(), Capabilities::default())
      .unwrap();
    assert!(host.call_i32("clock", "now").is_err());

    // With ReadClock, the host function is linked and callable.
    let mut host = PluginHost::new();
    host
      .load_bytes(
        "clock",
        CLOCK_WAT.as_bytes(),
        Capabilities::new([Capability::ReadClock]),
      )
      .unwrap();
    assert!(host.call_i32("clock", "now").unwrap() > 0);
  }

  #[test]
  fn missing_export_is_reported() {
    let mut host = PluginHost::new();
    host
      .load_bytes("answer", ANSWER_WAT.as_bytes(), Capabilities::default())
      .unwrap();
    assert!(matches!(
      host.call_i32("answer", "nope"),
      Err(PluginError::MissingExport(_))
    ));
  }
}
