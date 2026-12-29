// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `fingerprint.touch`, `fingerprint.status` (LVMP 1.12 `biometric.*`, ADR 0037): one of ten fingers touches the reader.
//! The reader is Android's own virtual one (`hardware/interfaces/biometrics/fingerprint/aidl/default`): system properties
//! say what it is to see, and `cmd fingerprint fingerdown` puts the finger down. That command works on debuggable builds
//! with the setting below; every image of the board is one.

use serde_json::{Value, json};

use crate::ops::{Outcome, run};

const FINGERS: std::ops::RangeInclusive<u64> = 1..=10;
/// The fingers the user added in Android's settings, kept by the reader: `1,2`.
const ENROLLED: &str = "persist.vendor.fingerprint.virtual.enrollments";
/// The finger the reader compares when an app or the lock screen asks.
const FINGER: &str = "vendor.fingerprint.virtual.enrollment_hit";
/// What it adds when Android's settings ask for a finger: number, the steps in ms, success.
const NEXT: &str = "vendor.fingerprint.virtual.next_enrollment";
const VIRTUAL: &str = "biometric_virtual_enabled";
/// The bar in Android's settings moves in four steps.
const STEPS: &str = "300,300,300,300";

pub fn status() -> Outcome {
    let enrolled = run("/system/bin/getprop", &[ENROLLED])?;
    Ok(json!({"enrolled": numbers(&enrolled)}))
}

/// `finger`: 1-10. While Android adds a finger, this one is added; otherwise it opens what waits for a finger when it was
/// added before, and is refused when not. When nothing waits for a finger, nothing happens.
pub fn touch(params: &Value) -> Outcome {
    let finger = params.get("finger").and_then(Value::as_u64).filter(|finger| FINGERS.contains(finger));
    let finger = finger.ok_or(("invalid_params", "finger is 1-10".to_owned()))?.to_string();
    if run("/system/bin/cmd", &["settings", "get", "secure", VIRTUAL])? != "1" {
        run("/system/bin/cmd", &["settings", "put", "secure", VIRTUAL, "1"])?;
    }
    run("/system/bin/setprop", &[NEXT, &format!("{finger}:{STEPS}:true")])?;
    run("/system/bin/setprop", &[FINGER, &finger])?;
    run("/system/bin/cmd", &["fingerprint", "fingerdown"])?;
    Ok(json!({}))
}

fn numbers(list: &str) -> Vec<u64> {
    let mut fingers: Vec<u64> = list.split(',').filter_map(|number| number.trim().parse().ok()).collect();
    fingers.retain(|finger| *finger > 0);
    fingers.sort_unstable();
    fingers.dedup();
    fingers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readers_list_is_read() {
        assert_eq!(numbers("3,1,,1"), [1, 3]);
        assert!(numbers("").is_empty());
    }

    #[test]
    fn there_are_ten_fingers() {
        for finger in [json!(0), json!(11), json!("1"), Value::Null] {
            assert_eq!(touch(&json!({"finger": finger})).unwrap_err().0, "invalid_params");
        }
    }
}
