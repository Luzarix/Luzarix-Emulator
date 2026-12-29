// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Devices made while the service gave every profile the same values for what a configuration left out. Now the
//! profile decides (`docs/config.md`); their configurations get the old values written into them once, so that a
//! present device keeps its processors, memory, screen and the size of its data.

use std::fs;
use std::io;

use luz_config::config::DeviceConfig;

use crate::paths::DataDirs;
use crate::records::{self, DeviceRecord};

const CPUS: u8 = 2;
const MEMORY_MIB: u32 = 2048;
const WIDTH: u32 = 720;
const HEIGHT: u32 = 1280;
const DPI: u16 = 320;
const USERDATA_MIB: u32 = 6144;

/// Writes the old values into `records` unless this data folder was through it. When a write fails, the next start does
/// it again.
pub(crate) fn keep(dirs: &DataDirs, records: &mut [DeviceRecord]) -> io::Result<()> {
    let done = dirs.absent_values();
    if done.exists() {
        return Ok(());
    }
    for record in records {
        let before = record.config.clone();
        write_out(&mut record.config);
        if record.config != before {
            records::save(dirs, record)?;
        }
    }
    fs::create_dir_all(dirs.devices())?;
    fs::write(done, "{\"absent_members\":\"profile\"}\n")
}

fn write_out(config: &mut DeviceConfig) {
    let cpu = config.cpu.get_or_insert_default();
    cpu.count.get_or_insert(CPUS);
    let memory = config.memory.get_or_insert_default();
    memory.size_mib.get_or_insert(MEMORY_MIB);
    let display = config.display.get_or_insert_default();
    display.width.get_or_insert(WIDTH);
    display.height.get_or_insert(HEIGHT);
    display.dpi.get_or_insert(DPI);
    let disks = config.disks.get_or_insert_default();
    disks.userdata_size_mib.get_or_insert(USERDATA_MIB);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::load_all;

    fn record(id: &str, config: &str) -> DeviceRecord {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "creator": "luzctl", "created_at_ms": 1, "adb_port": 7100,
            "config": serde_json::from_str::<serde_json::Value>(config).unwrap(),
        }))
        .unwrap()
    }

    #[test]
    fn present_devices_keep_what_they_had_and_later_ones_follow_the_profile() {
        let root = std::env::temp_dir().join(format!("luz-absent-values-{}", std::process::id()));
        let dirs = DataDirs::under(&root);
        let made_before = record(
            "a",
            r#"{"luz_config":"1.3","profile":"testing","image":{"id":"img"},"cpu":{"count":4},"display":{"keep_on":true}}"#,
        );
        records::save(&dirs, &made_before).unwrap();
        let kept = load_all(&dirs).remove(0).config;
        assert_eq!(kept.cpu.as_ref().unwrap().count, Some(4), "its own value");
        assert_eq!(kept.memory.as_ref().unwrap().size_mib, Some(2048));
        let display = kept.display.as_ref().unwrap();
        assert_eq!(
            (display.width, display.height, display.dpi, display.keep_on),
            (Some(720), Some(1280), Some(320), Some(true))
        );
        assert_eq!(kept.disks.as_ref().unwrap().userdata_size_mib, Some(6144));

        let made_after = record(
            "b",
            r#"{"luz_config":"1.3","profile":"testing","image":{"id":"img"}}"#,
        );
        records::save(&dirs, &made_after).unwrap();
        let again = load_all(&dirs);
        assert!(again.iter().any(|found| found.config == kept), "once");
        assert!(again.contains(&made_after), "nothing is written into it");
        fs::remove_dir_all(root).ok();
    }
}
