// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `audio.*` without a guest; nothing plays and nothing records, so no speaker or microphone is opened.

use serde_json::json;

use super::Board;

#[test]
fn the_sound_has_a_volume_and_an_input_that_starts_silent() {
    let board = Board::with("sound", json!({"mode": "none"}), "runtime");
    let quiet = board.result("audio.output.set", json!({"volume": 30, "muted": true}));
    let silent = json!({"playing": false, "recording": false, "volume": 30, "muted": true, "input": "silence"});
    assert_eq!(quiet, silent);
    board.result("audio.output.set", json!({"muted": false}));
    let status = board.result("audio.status", json!({}));
    assert_eq!(
        (&status["volume"], &status["muted"]),
        (&json!(30), &json!(false))
    );
    let text = board.dir.join("a.wav");
    std::fs::write(&text, "no sound").expect("a test file");
    for (params, kind) in [
        (json!({"source": "file"}), "invalid_params"),
        (json!({"source": "file", "path": "a.wav"}), "invalid_params"),
        (
            json!({"source": "file", "path": board.dir.join("b.wav")}),
            "not_found",
        ),
        (json!({"source": "file", "path": text}), "invalid_params"),
        (
            json!({"source": "microphone", "path": text}),
            "invalid_params",
        ),
        (
            json!({"source": "silence", "repeat": true}),
            "invalid_params",
        ),
    ] {
        assert_eq!(
            board.refusal("audio.input.set", params.clone()),
            kind,
            "{params}"
        );
    }
    assert_eq!(
        board.refusal("audio.output.set", json!({"volume": 101})),
        "invalid_params"
    );
    let status = board.result("audio.input.set", json!({"source": "microphone"}));
    assert_eq!(
        (&status["input"], &status["recording"]),
        (&json!("microphone"), &json!(false))
    );
    let listen = board.result("audio.listen", json!({}));
    let endpoint = listen["endpoint"].as_str().expect("a pipe");
    assert_eq!(
        listen,
        json!({"endpoint": endpoint, "rate": 48_000, "channels": 2, "block_frames": 480})
    );
    luz_sound::hear(endpoint, std::time::Duration::from_secs(5)).expect("a pipe that is served");
    for path in ["crosvm", "off"] {
        let board = Board::with(&format!("sound-{path}"), json!({"mode": "none"}), path);
        for method in ["audio.status", "audio.listen"] {
            assert_eq!(board.refusal(method, json!({})), "not_supported");
        }
    }
}
