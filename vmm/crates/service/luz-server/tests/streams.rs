// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Screen streams (ADR 0023) through the service, with the fake runtime: the checks before a stream starts and its
//! events when the device has no frames to send.
#![cfg(windows)]

mod common;

use common::{WAIT, config, service, service_with};
use luz_api_client::Client;
use luz_runner::fake::START_FILE;
use luz_stream::{Codec, encoders};
use serde_json::json;

#[test]
fn a_stream_needs_a_running_device_and_ends_with_a_reason() {
    let setup = service("streams");
    let cli = Client::connect_to(
        &setup.endpoint,
        "luzctl/0.1.0",
        &["stream.state", "device.state"],
        WAIT,
    )
    .expect("client");
    cli.call(
        "devices.create",
        Some(json!({ "name": "Phone", "config": config() })),
    )
    .unwrap();
    let whip = json!({ "device": "Phone", "url": "http://127.0.0.1:9/whip", "token": "secret" });
    assert_eq!(
        cli.call("stream.start", Some(whip.clone()))
            .unwrap_err()
            .kind,
        "vm_state"
    );
    assert_eq!(
        cli.call("stream.stop", Some(json!({ "stream": "nope" })))
            .unwrap_err()
            .kind,
        "not_found"
    );

    cli.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    cli.wait_for(WAIT, |event, params| {
        event == "device.state" && params["state"] == "running"
    })
    .expect("running");
    let started = cli.call("stream.start", Some(whip)).unwrap();
    assert_eq!(started["state"], "connecting");
    assert_eq!(
        (started["fps"].as_u64(), started["bitrate_kbps"].as_u64()),
        (Some(30), Some(4000))
    );
    assert!(started.get("token").is_none());
    assert_eq!(started["sound"], false);
    // The fake runtime publishes no frame ring: the stream ends at once, and is forgotten.
    let (_, ended) = cli
        .wait_for(WAIT, |event, params| {
            event == "stream.state" && params["state"] == "ended"
        })
        .expect("ended");
    assert_eq!(ended["id"], started["id"]);
    assert_eq!(ended["reason"], "device_stopped");
    assert_eq!(
        cli.call("stream.list", None).unwrap(),
        json!({ "streams": [] })
    );
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}

#[test]
fn a_stream_carries_sound_when_the_device_gives_it() {
    for (name, how) in [("silent", ""), ("sounds", "sounds")] {
        let setup = service_with(name, |root, _| {
            let image = root.join("images").join("android-17-x86_64-luz");
            std::fs::write(image.join(START_FILE), how).expect("start file");
        });
        let events = ["stream.state", "device.state"];
        let cli = Client::connect_to(&setup.endpoint, "luzctl/0.1.0", &events, WAIT).unwrap();
        let device = json!({ "name": "Phone", "config": config() });
        cli.call("devices.create", Some(device)).unwrap();
        cli.call("devices.start", Some(json!({ "device": "Phone" })))
            .unwrap();
        cli.wait_for(WAIT, |event, params| {
            event == "device.state" && params["state"] == "running"
        })
        .expect("running");
        let whip = json!({ "device": "Phone", "url": "http://127.0.0.1:9/whip", "sound": true });
        let started = cli.call("stream.start", Some(whip));
        if how.is_empty() {
            let refused = started.unwrap_err();
            assert_eq!(refused.kind, "not_supported");
            assert!(refused.message.contains("switched off"), "{refused:?}");
            let streams = cli.call("stream.list", None).unwrap();
            assert_eq!(streams, json!({ "streams": [] }));
        } else {
            assert_eq!(started.unwrap()["sound"], true);
        }
        cli.call("devices.kill", Some(json!({ "device": "Phone" })))
            .unwrap();
    }
}

/// A stream in a codec nobody encodes here never starts; one that is encoded goes on to the device, which has no frames.
#[test]
fn a_named_codec_is_sent_or_refused_at_once() {
    let setup = service("codecs");
    let events = ["stream.state", "device.state"];
    let cli = Client::connect_to(&setup.endpoint, "luzctl/0.1.0", &events, WAIT).unwrap();
    let device = json!({ "name": "Phone", "config": config() });
    cli.call("devices.create", Some(device)).unwrap();
    cli.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    cli.wait_for(WAIT, |event, params| {
        event == "device.state" && params["state"] == "running"
    })
    .expect("running");
    let start = |codec: &str| {
        let whip = json!({ "device": "Phone", "url": "http://127.0.0.1:9/whip", "codec": codec });
        cli.call("stream.start", Some(whip))
    };
    for codec in Codec::ALL {
        let started = start(codec.word());
        match encoders::check(None, codec) {
            Ok(()) => {
                let started = started.unwrap();
                assert_eq!(started["state"], "connecting");
                assert!(started.get("codec").is_none(), "the server decides");
            }
            Err(reason) => {
                let refused = started.unwrap_err();
                assert_eq!(
                    (&*refused.kind, &refused.message),
                    ("not_supported", &reason)
                );
                assert_eq!(refused.error.unwrap()["data"]["detail"], "codec");
            }
        }
    }
    assert!(start("auto").is_ok());
    assert_eq!(start("vp9").unwrap_err().kind, "invalid_params");
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}
