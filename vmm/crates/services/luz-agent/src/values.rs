// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON members read the way the Python runtime read them, and the wall clock in milliseconds.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// Milliseconds since the Unix epoch of `time` (0 before it).
pub(crate) fn unix_ms(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| {
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    })
}

pub(crate) fn now_ms() -> i64 {
    unix_ms(SystemTime::now())
}

/// Python's `int(value or 0)` of a JSON value.
pub(crate) fn integer(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|n| n as i64))
            .unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        Some(Value::Bool(flag)) => i64::from(*flag),
        _ => 0,
    }
}

/// A member as text: a string as is, nothing as `""`, anything else as JSON.
pub(crate) fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn members_read_as_python_did() {
        assert_eq!(integer(Some(&json!("12"))), 12);
        assert_eq!(integer(Some(&json!(3.9))), 3);
        assert_eq!(integer(Some(&json!(null))), 0);
        assert_eq!(integer(None), 0);
        assert_eq!(text(Some(&json!(5))), "5");
        assert_eq!(text(None), "");
        assert_eq!(unix_ms(UNIX_EPOCH), 0);
    }
}
