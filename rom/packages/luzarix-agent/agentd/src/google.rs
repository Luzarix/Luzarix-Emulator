// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `google.id` (LVMP 1.5 `agent.google.id`, ADR 0012): the Google Services Framework id the device got at its
//! check-in with Google, read from Google services' own settings store; `null` without Google services or before
//! the check-in.

use std::path::Path;

use serde_json::json;

use crate::ops::{Outcome, run};

/// Where Google services keep their settings: GmsCore today, GSF in older releases.
const STORES: [&str; 2] = [
    "/data/data/com.google.android.gms/databases/gservices.db",
    "/data/data/com.google.android.gsf/databases/gservices.db",
];
const QUERY: &str = "select value from main where name = 'android_id'";

/// The id when `value` is one: up to 20 decimal digits.
pub fn digits(value: &str) -> Option<String> {
    let value = value.trim();
    let valid = !value.is_empty() && value.len() <= 20 && value.chars().all(|c| c.is_ascii_digit());
    valid.then(|| value.to_owned())
}

pub fn id() -> Outcome {
    for store in STORES.iter().filter(|store| Path::new(store).is_file()) {
        let value = run("/system/bin/sqlite3", &["-readonly", store, QUERY])?;
        if let Some(id) = digits(&value) {
            return Ok(json!({"gsf_id": id}));
        }
    }
    Ok(json!({"gsf_id": null}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_decimal_ids_pass() {
        assert_eq!(digits("3730492593246490508\n").as_deref(), Some("3730492593246490508"));
        assert_eq!(digits(""), None);
        assert_eq!(digits("abc"), None);
        assert_eq!(digits("123456789012345678901"), None);
    }
}
