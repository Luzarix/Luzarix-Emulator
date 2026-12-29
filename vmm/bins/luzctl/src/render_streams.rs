// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text of `streams list` and of the state lines `streams start` prints (ADR 0023).

use serde_json::Value;

use crate::render::{table, text};

/// `ID  DEVICE  STATE  SOURCE  CODEC  ENCODER  FPS  KBIT/S  SOUND  FRAMES  LATENCY  URL` per stream.
pub fn list(list: &Value) -> String {
    let rows: Vec<Vec<String>> = list["streams"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|stream| {
            vec![
                text(&stream["id"]),
                text(&stream["device"]),
                text(&stream["state"]),
                text(&stream["source"]),
                codec(stream).into(),
                encoder(stream),
                text(&stream["fps"]),
                text(&stream["bitrate_kbps"]),
                sound(stream).into(),
                text(&stream["frames"]),
                latency(stream),
                text(&stream["url"]),
            ]
        })
        .collect();
    table(
        &[
            "ID", "DEVICE", "STATE", "SOURCE", "CODEC", "ENCODER", "FPS", "KBIT/S", "SOUND",
            "FRAMES", "LATENCY", "URL",
        ],
        &rows,
    )
}

/// `HEVC` (1.9), `-` before the server has answered or from an older service.
fn codec(stream: &Value) -> &str {
    codec_name(stream["codec"].as_str().unwrap_or("-"))
}

/// A codec of the API as people write it.
pub fn codec_name(codec: &str) -> &str {
    match codec {
        "h264" => "H.264",
        "hevc" => "HEVC",
        "av1" => "AV1",
        other => other,
    }
}

/// `NVIDIA H.264 Encoder MFT (hardware)`, `-` while the encoder is not open yet.
fn encoder(stream: &Value) -> String {
    match (stream["encoder"].as_str(), stream["hardware"].as_bool()) {
        (Some(name), Some(true)) => format!("{name} (hardware)"),
        (Some(name), _) => format!("{name} (software)"),
        (None, _) => "-".into(),
    }
}

/// `yes`, `no`, or `refused` when it was asked for (1.9).
fn sound(stream: &Value) -> &'static str {
    match (stream["sound"].as_bool(), stream.get("sound_error")) {
        (Some(true), _) => "yes",
        (_, Some(_)) => "refused",
        _ => "no",
    }
}

/// `18/31 ms` (median / 95th percentile of the last frames, 1.7), `-` before the first frame or from an older service.
fn latency(stream: &Value) -> String {
    let ms = |key: &str| stream["latency"][key].as_u64().map(|us| (us + 500) / 1000);
    match (ms("p50_us"), ms("p95_us")) {
        (Some(p50), Some(p95)) => format!("{p50}/{p95} ms"),
        _ => "-".into(),
    }
}

/// One line for a state of a stream.
pub fn line(stream: &Value) -> String {
    let id = text(&stream["id"]);
    match stream["state"].as_str() {
        Some("live") => format!(
            "stream {id} live from {}{}, {}, {} fps, {} kbit/s{}",
            text(&stream["source"]),
            match codec(stream) {
                "-" => String::new(),
                codec => format!(" as {codec}"),
            },
            encoder(stream),
            text(&stream["fps"]),
            text(&stream["bitrate_kbps"]),
            match (stream["sound"].as_bool(), stream["sound_error"].as_str()) {
                (Some(true), _) => ", with sound".into(),
                (_, Some(reason)) => format!(", without sound: {reason}"),
                _ => String::new(),
            }
        ),
        Some("ended") => format!(
            "stream {id} ended ({}), {} frames sent",
            text(&stream["reason"]),
            text(&stream["frames"])
        ),
        _ => match stream["sound_error"].as_str() {
            Some(reason) => format!("stream {id} goes on without sound: {reason}"),
            None => format!("stream {id} connecting to {}", text(&stream["url"])),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stream(state: &str) -> Value {
        json!({ "id": "3f2a9c1d", "device": "6f1c2a7e", "url": "http://127.0.0.1:8889/phone/whip", "state": state,
            "fps": 30, "bitrate_kbps": 4000, "source": "textures", "encoder": "NVIDIA H.264 Encoder MFT",
            "codec": "h264", "hardware": true, "sound": true, "frames": 358, "started_at_ms": 1, "reason": "stopped",
            "latency": { "p50_us": 17_600, "p95_us": 30_900, "frames": 64 } })
    }

    #[test]
    fn texts() {
        let connecting = json!({ "id": "9b01", "device": "6f1c2a7e", "url": "https://media.example/whip",
            "state": "connecting", "fps": 30, "bitrate_kbps": 4000, "frames": 0, "started_at_ms": 1 });
        let mut no_sound = stream("live");
        no_sound["sound"] = json!(false);
        no_sound["sound_error"] = json!("the WHIP server refused the sound track");
        let out = [
            list(&json!({ "streams": [stream("live"), connecting.clone()] })),
            list(&json!({ "streams": [] })),
            line(&connecting),
            line(&stream("live")),
            line(&no_sound),
            line(&stream("ended")),
        ];
        insta::assert_snapshot!(out.join("\n\n---\n\n"));
    }
}
