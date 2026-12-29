// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn text(value: &str) -> Option<String> {
    Some(value.into())
}

#[test]
fn a_device_that_never_booted_always_has_a_reason() {
    for goodbye in [Goodbye::Said, Goodbye::Silent] {
        let plain = why_it_ended(Ok(goodbye), false, false, None, None).unwrap();
        assert!(plain.contains("before Android had started"), "{plain}");
        let written = why_it_ended(Ok(goodbye), false, false, None, text("no disk"));
        assert_eq!(written, text("no disk"));
        let known = why_it_ended(
            Ok(goodbye),
            false,
            false,
            text("it crashed"),
            text("no disk"),
        );
        assert_eq!(known, text("it crashed"));
    }
    let refused = why_it_ended(Err("no control channel".into()), false, false, None, None);
    assert_eq!(refused, text("no control channel"));
}

#[test]
fn a_booted_device_has_one_unless_android_ended_it() {
    let warnings = || text("a warning of an hour ago");
    assert_eq!(
        why_it_ended(Ok(Goodbye::Said), true, false, None, warnings()),
        None
    );
    let lost = why_it_ended(
        Ok(Goodbye::Said),
        true,
        true,
        None,
        text("the graphics card was reset"),
    );
    assert_eq!(lost, text("the graphics card was reset"));
    let crashed = why_it_ended(
        Ok(Goodbye::Said),
        true,
        false,
        text("it crashed"),
        warnings(),
    );
    assert_eq!(crashed, text("it crashed"));
    let gone = why_it_ended(Ok(Goodbye::Silent), true, false, None, warnings()).unwrap();
    assert!(gone.contains("luzvm"), "{gone}");
}

#[test]
fn only_an_end_without_a_cause_of_its_own_is_read() {
    let dir = std::env::temp_dir().join(format!("luz-watch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(unasked_end(&dir), None);
    for (reason, found) in [
        ("vm_ended", text("it crashed")),
        ("vm_failed", text("it crashed")),
        ("gpu_lost", None),
        ("stopped", None),
    ] {
        let end = serde_json::json!({ "reason": reason, "detail": "it crashed", "booted": true });
        fs::write(dir.join(EXIT_FILE), end.to_string()).unwrap();
        assert_eq!(unasked_end(&dir), found, "{reason}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_runtime_that_ends_without_a_word_crashed() {
    let dir = std::env::temp_dir().join(format!("luz-watch-crash-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let silent = Ok(Goodbye::Silent);
    assert!(runtime_crashed(&silent, true, &dir));
    assert!(!runtime_crashed(&silent, false, &dir), "it never booted");
    assert!(!runtime_crashed(&Ok(Goodbye::Said), true, &dir));
    // The connection broke, but the runtime went on and saw the end.
    fs::write(dir.join(EXIT_FILE), r#"{"reason":"stopped"}"#).unwrap();
    assert!(!runtime_crashed(&silent, true, &dir));
    fs::remove_dir_all(&dir).unwrap();
}
