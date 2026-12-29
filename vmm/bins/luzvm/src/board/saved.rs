// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the board's services keep with a saved Android (ADR 0040): the key its agent was given when it started, which
//! it never asks for again, and a sensor channel that ends with a whole message. Everything else connects anew, as after a
//! lost connection.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use luz_agent::AgentKey;
use luz_device::saved::KeepsState;
use luz_device::spec::DeviceSpec;
use luz_platform::file::create_private;

use super::parts::Parts;
use super::spawn;

const AGENT_KEY: &str = "agent.key";

/// The key of the loaded Android's agent, or one for the Android that boots now.
pub fn agent_key(spec: &DeviceSpec) -> io::Result<AgentKey> {
    let Some(kept) = &spec.resume_from else {
        return AgentKey::generate();
    };
    let bytes = fs::read(kept.join(AGENT_KEY))?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    Ok(AgentKey::from_bytes(bytes))
}

pub struct SameAndroid(pub Arc<Parts>);

impl KeepsState for SameAndroid {
    fn stops(&self) {
        self.0.sensors.hold();
    }

    fn save(&self, folder: &Path) -> io::Result<()> {
        create_private(&folder.join(AGENT_KEY))?.write_all(self.0.key.bytes())
    }

    fn went_on(&self) {
        self.0.sensors.release();
        let parts = self.0.clone();
        spawn("time-after-save", move || {
            if let Err(error) = parts.clock.sync() {
                (parts.log)(&format!("the clock after a save: {error}"));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_loaded_android_is_met_with_the_key_it_knows() {
        let kept = std::env::temp_dir().join(format!("luz-kept-{}", std::process::id()));
        fs::create_dir_all(&kept).unwrap();
        let mut spec: DeviceSpec = serde_json::from_value(json!({
            "uuid": "u", "name": "n", "device_dir": "d", "image_dir": "i", "crosvm": "c"}))
        .unwrap();
        let one = agent_key(&spec).unwrap();
        assert_ne!(
            one,
            agent_key(&spec).unwrap(),
            "a boot has a key of its own"
        );
        fs::write(kept.join(AGENT_KEY), one.bytes()).unwrap();
        spec.resume_from = Some(kept.clone());
        assert_eq!(agent_key(&spec).unwrap(), one);
        fs::write(kept.join(AGENT_KEY), b"short").unwrap();
        assert!(agent_key(&spec).is_err());
        fs::remove_dir_all(kept).unwrap();
    }
}
