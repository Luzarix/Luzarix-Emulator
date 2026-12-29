// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The runtime's own log `runtime.jsonl` in the device folder: one JSON object per line
//! (`{ts, level, target, device, msg}`), safe to write from any thread.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use luz_platform::log_file::LogFile;
use serde_json::json;

/// File name of the log.
pub const LOG_FILE: &str = "runtime.jsonl";

/// File name of the runtime's error output (the service's reason for a failed start).
pub const ERROR_FILE: &str = "runtime.err";

/// Log of one device; clones write to the same file.
#[derive(Clone)]
pub struct Log {
    file: Arc<Mutex<LogFile>>,
    device: String,
}

impl Log {
    pub fn new(device_dir: &Path, device: &str) -> Log {
        Log {
            file: Arc::new(Mutex::new(LogFile::new(device_dir.join(LOG_FILE)))),
            device: device.into(),
        }
    }

    /// Writes one `info` line; a log that cannot be written never stops the device.
    pub fn info(&self, message: &str) {
        self.write("info", message);
    }

    /// Writes one `warn` line.
    pub fn warn(&self, message: &str) {
        self.write("warn", message);
    }

    /// Writes one `error` line: why the device ended.
    pub fn error(&self, message: &str) {
        self.write("error", message);
    }

    fn write(&self, level: &str, message: &str) {
        let line = json!({"ts": utc_now(), "level": level, "target": "luzvm", "device": self.device,
            "msg": message});
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        file.write(format!("{line}\n").as_bytes());
    }

    /// A callback for services that log one line at a time.
    pub fn sink(&self) -> impl Fn(&str) + Send + Sync + Clone + 'static {
        let log = self.clone();
        move |message: &str| log.info(message)
    }
}

/// The current time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    utc_text(seconds)
}

/// `seconds` since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ` (the civil calendar of H. Hinnant's `civil_from_days`).
pub fn utc_text(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_times() {
        assert_eq!(utc_text(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_text(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_text(1_798_502_400 + 3_661), "2026-12-29T01:01:01Z");
    }
}
