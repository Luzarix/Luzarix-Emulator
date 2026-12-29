// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Network conditions of a device (stage A5): latency, jitter, loss, bandwidth on the board's NIC.
//!
//! Applied in the guest by luzarix-agent `net.conditions` through the closure the caller gives. Presets
//! carry typical figures of each network kind; `auto` (default) follows the mobile network's generation
//! (2G: EDGE speeds, 3G: HSPA, 4G: LTE, 5G: NR) and leaves Wi-Fi as the host's network is. The choice is
//! kept in the device's `network.json` (`conditions`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::error::Error;

mod presets;

use presets::rat_preset;
pub use presets::{PRESET_NAMES, preset};

/// The condition fields the agent takes.
pub const FIELDS: [&str; 6] = [
    "latency_ms",
    "jitter_ms",
    "loss_pct",
    "down_kbps",
    "up_kbps",
    "offline",
];
/// Seconds between checks of the generation for `auto`.
pub const WATCH_SECONDS: u64 = 30;

/// Applies values in the guest (the agent's `net.conditions`); returns its answer.
pub type ApplyFn = Box<dyn Fn(&Map<String, Value>) -> Result<Value, Error> + Send>;
/// The mobile network's current generation (`gsm` … `nr`), `None` when unknown.
pub type GenerationFn = Box<dyn Fn() -> Option<String> + Send>;
/// A log line.
pub type LogFn = Box<dyn Fn(&str) + Send>;

/// The device's conditions: what is chosen, what is applied, re-applied when the generation changes.
pub struct NetConditions {
    path: PathBuf,
    mode: String,
    /// `{"auto": true}`, `{"auto": false, "preset": …}` or `{"auto": false, "values": {…}}`.
    pub choice: Map<String, Value>,
    pub applied: Map<String, Value>,
    pub applied_for: Option<String>,
    apply: ApplyFn,
    generation: GenerationFn,
    log: LogFn,
}

impl NetConditions {
    /// The conditions of the device in `device_dir`, its network `mode` and stored `conditions`.
    pub fn new(
        device_dir: &Path,
        mode: &str,
        stored: Option<&Value>,
        apply: ApplyFn,
        generation: GenerationFn,
        log: LogFn,
    ) -> NetConditions {
        let choice = stored
            .and_then(Value::as_object)
            .filter(|c| !c.is_empty())
            .cloned()
            .unwrap_or_else(auto_choice);
        NetConditions {
            path: device_dir.join("network.json"),
            mode: mode.to_string(),
            choice,
            applied: Map::new(),
            applied_for: None,
            apply,
            generation,
            log,
        }
    }

    fn is_auto(&self) -> bool {
        self.choice
            .get("auto")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// The values the choice means now.
    pub fn target(&self) -> Map<String, Value> {
        if self.is_auto() {
            let rat = if self.mode == "mobile" {
                (self.generation)()
            } else {
                None
            };
            return rat
                .as_deref()
                .and_then(rat_preset)
                .and_then(preset)
                .unwrap_or_default();
        }
        if let Some(name) = self
            .choice
            .get("preset")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
        {
            return preset(name).unwrap_or_default();
        }
        let values = self.choice.get("values").and_then(Value::as_object);
        values
            .map(|v| {
                v.iter()
                    .filter(|(k, _)| FIELDS.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Applies the choice in the guest.
    pub fn apply(&mut self) -> Result<Value, Error> {
        let values = self.target();
        let result = (self.apply)(&values)?;
        self.applied_for = (self.generation)();
        let shown = if values.is_empty() {
            "none".to_string()
        } else {
            Value::Object(values.clone()).to_string()
        };
        (self.log)(&format!(
            "net conditions: {} -> {shown}",
            self.describe_choice()
        ));
        self.applied = values;
        Ok(result)
    }

    /// `net.conditions.set`: a preset (or `auto`), `auto`, or values; kept, applied, the status returned.
    pub fn set(
        &mut self,
        preset_name: Option<&str>,
        auto: Option<bool>,
        values: Map<String, Value>,
    ) -> Result<ConditionsStatus, Error> {
        if let Some(name) = preset_name.filter(|p| *p != "auto" && preset(p).is_none()) {
            let mut names: Vec<&str> = PRESET_NAMES.to_vec();
            names.push("auto");
            return Err(Error::invalid(format!(
                "preset must be one of {names:?}, not {name}"
            )));
        }
        let mut unknown: Vec<&String> = values
            .keys()
            .filter(|k| !FIELDS.contains(&k.as_str()))
            .collect();
        if !unknown.is_empty() {
            unknown.sort();
            return Err(Error::invalid(format!("unknown fields {unknown:?}")));
        }
        self.choice = if preset_name == Some("auto")
            || (auto == Some(true) && preset_name.is_none() && values.is_empty())
        {
            auto_choice()
        } else if let Some(name) = preset_name {
            json!({"auto": false, "preset": name})
                .as_object()
                .cloned()
                .unwrap_or_default()
        } else if !values.is_empty() {
            json!({"auto": false, "values": values})
                .as_object()
                .cloned()
                .unwrap_or_default()
        } else {
            return Err(Error::invalid("give a preset, auto, or values"));
        };
        self.save()?;
        self.apply()?;
        Ok(self.status())
    }

    /// `net.conditions.status`.
    pub fn status(&self) -> ConditionsStatus {
        ConditionsStatus {
            choice: self.describe_choice(),
            auto: self.is_auto(),
            applied: self.applied.clone(),
            generation: self.applied_for.clone(),
        }
    }

    /// `auto`, the preset's name or `custom`.
    pub fn describe_choice(&self) -> String {
        if self.is_auto() {
            return "auto".into();
        }
        match self.choice.get("preset").and_then(Value::as_str) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => "custom".into(),
        }
    }

    /// `auto` and the generation changed since the last apply.
    pub fn stale(&self) -> bool {
        self.is_auto() && self.applied_for != (self.generation)()
    }

    fn save(&self) -> Result<(), Error> {
        let mut stored = fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        stored.insert("conditions".into(), Value::Object(self.choice.clone()));
        let text =
            serde_json::to_string_pretty(&stored).map_err(|e| Error::invalid(e.to_string()))?;
        fs::write(&self.path, text + "\n")?;
        Ok(())
    }
}

fn auto_choice() -> Map<String, Value> {
    let mut choice = Map::new();
    choice.insert("auto".into(), Value::Bool(true));
    choice
}

/// What `net.conditions.status` and `.set` return.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConditionsStatus {
    pub choice: String,
    pub auto: bool,
    pub applied: Map<String, Value>,
    pub generation: Option<String>,
}

/// Re-applies `auto` when the mobile network's generation changes (thread `net-conditions`).
pub fn watch(
    conditions: Arc<Mutex<NetConditions>>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("net-conditions".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(WATCH_SECONDS));
                let Ok(mut guard) = conditions.lock() else {
                    return;
                };
                if guard.stale()
                    && let Err(error) = guard.apply()
                {
                    (guard.log)(&format!("net conditions: {}", error.message));
                }
            }
        })
}
