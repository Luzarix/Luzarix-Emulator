// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The machine a state was saved on and the one that would go on: a guest cannot be told that its processor, its
//! devices or its hypervisor changed while it stood still.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::SnapshotError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    /// The program that wrote the state: another build may lay it out differently.
    pub crosvm_sha256: String,
    /// The computer: `processor`, `system`.
    pub host: BTreeMap<String, String>,
    /// The device's settings that Android has seen.
    pub settings: Map<String, Value>,
    pub layers: Vec<LayerFile>,
    /// Over crosvm's command line and environment: whatever the members above leave out.
    pub command_sha256: String,
}

/// A read-only disk of the device outside its folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerFile {
    pub path: String,
    pub bytes: u64,
    pub modified_ms: u64,
}

impl Machine {
    /// Fails with the first difference between the machine of a saved state and the one that would load it.
    pub fn same_as(&self, now: &Machine) -> Result<(), SnapshotError> {
        match self.difference(now) {
            None => Ok(()),
            Some(why) => Err(SnapshotError::Incompatible(why)),
        }
    }

    fn difference(&self, now: &Machine) -> Option<String> {
        if self.crosvm_sha256 != now.crosvm_sha256 {
            return Some("the state was saved with another runtime pack".into());
        }
        for (part, saved) in &self.host {
            let here = now.host.get(part).map_or("unknown", String::as_str);
            if here != saved {
                return Some(format!(
                    "the state was saved on another computer: its {part} is `{saved}`, here it is `{here}`"
                ));
            }
        }
        let names: BTreeSet<&String> = self.settings.keys().chain(now.settings.keys()).collect();
        if let Some(name) = names
            .into_iter()
            .find(|name| self.settings.get(*name) != now.settings.get(*name))
        {
            return Some(format!(
                "the device's setting `{name}` changed since the state was saved"
            ));
        }
        if self.layers != now.layers {
            return Some("the device's layers changed since the state was saved".into());
        }
        (self.command_sha256 != now.command_sha256)
            .then(|| "this version starts the virtual machine differently".into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn machine() -> Machine {
        serde_json::from_value(json!({
            "crosvm_sha256": "aa", "host": {"processor": "P", "system": "26200"},
            "settings": {"cpus": 4, "memory_mib": 2048},
            "layers": [{"path": "a.img", "bytes": 5, "modified_ms": 7}], "command_sha256": "bb",
        }))
        .unwrap()
    }

    #[test]
    fn only_the_same_machine_goes_on_and_the_first_difference_is_named() {
        assert!(machine().same_as(&machine()).is_ok());
        type Change = fn(&mut Machine);
        let changes: [(&str, Change); 6] = [
            ("runtime pack", |m| m.crosvm_sha256 = "cc".into()),
            ("its processor is `P`, here it is `Q`", |m| {
                m.host.insert("processor".into(), "Q".into());
            }),
            ("setting `cpus`", |m| {
                m.settings.insert("cpus".into(), json!(2));
            }),
            ("setting `camera`", |m| {
                m.settings.insert("camera".into(), json!(true));
            }),
            ("layers", |m| m.layers[0].modified_ms = 8),
            ("differently", |m| m.command_sha256 = "cc".into()),
        ];
        for (expected, change) in changes {
            let mut now = machine();
            change(&mut now);
            let refused = machine().same_as(&now).unwrap_err();
            assert!(matches!(refused, SnapshotError::Incompatible(_)));
            assert!(refused.to_string().contains(expected), "{refused}");
        }
    }
}
