// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Recordings with a script in the place of perfetto.

use std::os::unix::fs::PermissionsExt;

use super::*;

struct Place(PathBuf);

impl Place {
    /// A folder with a program that runs `script`.
    fn new(name: &str, script: &str) -> Place {
        let path = std::env::temp_dir().join(format!("luzarix-trace-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("perfetto"), format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(path.join("perfetto"), fs::Permissions::from_mode(0o755)).unwrap();
        Place(path)
    }

    fn begin(&self, recorder: &Recorder) -> Outcome {
        let params = json!({"duration_ms": 1000, "categories": ["input"]});
        recorder.begin(&params, &self.0.join("perfetto"), &self.0.join("trace"))
    }

    fn left(&self) -> bool {
        self.0.join("trace").exists()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn recorder() -> Recorder {
    Recorder { current: Mutex::new(None) }
}

/// Asks until the recording is done or fails.
fn wait(recorder: &Recorder, session: &Value) -> Outcome {
    for _ in 0..500 {
        let state = recorder.state(&json!({"session": session}))?;
        if state["done"] == true {
            return Ok(state);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the recording does not end");
}

#[test]
fn a_recording_is_read_in_parts() {
    // The program gets the configuration, and what it writes is the recording.
    let place = Place::new("read", "[ \"$*\" = \"--txt -c - -o -\" ] || exit 2\ncat\nhead -c 300000 /dev/zero");
    let recorder = recorder();
    let begun = place.begin(&recorder).unwrap();
    let session = &begun["session"];
    let ended = wait(&recorder, session).unwrap();
    assert!(ended["boot_ns"].as_u64() > begun["boot_ns"].as_u64());
    let config = trace_config::text(1000, &trace_config::categories(&json!({"categories": ["input"]})).unwrap());
    let first = recorder.read(&json!({"session": session, "offset": 0})).unwrap();
    assert_eq!(first["eof"], false);
    let whole = first["data"].as_str().unwrap();
    // Whole groups of three bytes are the same in any text that starts with them.
    let start = crate::package::base64(&config.as_bytes()[..config.len() / 3 * 3]);
    assert!(whole.starts_with(&start));
    let rest = recorder.read(&json!({"session": session, "offset": PART_LIMIT})).unwrap();
    let left = config.len() + 300_000 - PART_LIMIT;
    assert_eq!(rest["eof"], true);
    assert_eq!(rest["data"].as_str().unwrap().len(), left.div_ceil(3) * 4);
    let after = recorder.read(&json!({"session": session, "offset": u64::MAX})).unwrap();
    assert_eq!((after["data"].as_str(), after["eof"].as_bool()), (Some(""), Some(true)));
    recorder.end(&json!({"session": session})).unwrap();
    assert!(!place.left());
    assert_eq!(recorder.state(&json!({"session": session})).unwrap_err().0, "not_found");
}

#[test]
fn one_at_a_time_and_none_without_its_host() {
    let place = Place::new("busy", "exec sleep 60");
    let recorder = recorder();
    let session = place.begin(&recorder).unwrap()["session"].clone();
    assert_eq!(place.begin(&recorder).unwrap_err().0, "busy");
    assert_eq!(recorder.read(&json!({"session": session, "offset": 0})).unwrap_err().0, "vm_state");
    recorder.reap(IDLE);
    let child = recorder.lock().as_ref().unwrap().child.id();
    recorder.reap(Duration::ZERO);
    assert!(!place.left());
    assert!(!Path::new(&format!("/proc/{child}")).exists());
    // The end of a recording that is gone changes nothing for the next one.
    let next = place.begin(&recorder).unwrap()["session"].clone();
    recorder.end(&json!({"session": session})).unwrap();
    assert_eq!(recorder.state(&json!({"session": next})).unwrap()["done"], false);
    recorder.end(&json!({"session": next})).unwrap();
}

#[test]
fn what_perfetto_says_is_the_error() {
    let place = Place::new("failed", "cat > /dev/null\necho 'cannot connect to traced' >&2\nexit 1");
    let recorder = recorder();
    let session = place.begin(&recorder).unwrap()["session"].clone();
    let (kind, message) = wait(&recorder, &session).unwrap_err();
    assert_eq!(kind, "internal_error");
    assert!(message.ends_with("cannot connect to traced"), "{message}");
    assert!(!place.left());
}

#[test]
fn wrong_requests() {
    let place = Place::new("wrong", "true");
    let recorder = recorder();
    for params in [json!({}), json!({"duration_ms": 999}), json!({"duration_ms": 60_001})] {
        let refusal = recorder.begin(&params, &place.0.join("perfetto"), &place.0.join("trace")).unwrap_err();
        assert_eq!(refusal.0, "invalid_params");
    }
    let absent = recorder.begin(&json!({"duration_ms": 1000}), &place.0.join("none"), &place.0.join("trace"));
    assert_eq!(absent.unwrap_err().0, "not_supported");
}
