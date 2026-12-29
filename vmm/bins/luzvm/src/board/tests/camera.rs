// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `camera.*` without a guest: no app uses a camera, so no webcam is turned on.

use serde_json::json;

use super::Board;

/// A white BMP of 2 × 2.
const PICTURE: &[u8] =
    b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x02\0\0\0\x02\0\0\0\x01\0\x18\0\0\0\0\0\x10\0\0\0\
    \0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\xff\xff\xff\xff\xff\xff\0\0\xff\xff\xff\xff\xff\xff\0\0";

#[test]
fn the_cameras_begin_with_the_test_picture_and_take_another_source() {
    let board = Board::of("camera", json!({"camera": true}));
    let first = json!({"ready": false, "back": false, "front": false, "source": "test_picture"});
    assert_eq!(board.result("camera.status", json!({})), first);
    let picture = board.dir.join("a.bmp");
    std::fs::write(&picture, PICTURE).expect("a test file");
    let status = board.result(
        "camera.source.set",
        json!({"source": "image", "path": picture}),
    );
    assert_eq!(
        (&status["source"], &status["name"]),
        (&json!("image"), &json!("a.bmp"))
    );
    for (params, kind) in [
        (json!({"source": "image"}), "invalid_params"),
        (
            json!({"source": "image", "path": "a.bmp"}),
            "invalid_params",
        ),
        (
            json!({"source": "image", "path": board.dir.join("b.bmp")}),
            "not_found",
        ),
        (
            json!({"source": "video", "path": picture}),
            "invalid_params",
        ),
        (
            json!({"source": "webcam", "path": picture}),
            "invalid_params",
        ),
        (
            json!({"source": "image", "path": picture, "repeat": true}),
            "invalid_params",
        ),
        (
            json!({"source": "test_picture", "webcam": "one"}),
            "invalid_params",
        ),
        (json!({"source": "webcam", "webcam": "gone"}), "not_found"),
    ] {
        assert_eq!(
            board.refusal("camera.source.set", params.clone()),
            kind,
            "{params}"
        );
    }
    assert_eq!(
        board.result("camera.status", json!({})),
        status,
        "a refusal changes nothing"
    );
    let webcams = board.result("camera.webcams", json!({}));
    assert!(webcams["webcams"].is_array());
    let back = board.result("camera.source.set", json!({"source": "test_picture"}));
    assert_eq!(back, first);
}

#[test]
fn an_older_image_has_cameras_of_its_own() {
    let board = Board::of("camera-own", json!({}));
    for (method, params) in [
        ("camera.status", json!({})),
        ("camera.webcams", json!({})),
        ("camera.source.set", json!({"source": "test_picture"})),
    ] {
        assert_eq!(board.refusal(method, params), "not_supported", "{method}");
    }
}
