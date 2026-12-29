// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Any bytes on an LVMP connection: decoding never panics, and both outcomes encode back to JSON.

#![no_main]

use libfuzzer_sys::fuzz_target;
use luz_control::protocol::decode_request;

fuzz_target!(|data: &[u8]| {
    let encoded = match decode_request(data) {
        Ok(request) => serde_json::to_vec(&request),
        Err(response) => serde_json::to_vec(&response),
    };
    assert!(encoded.is_ok(), "decoded message must encode");
});
