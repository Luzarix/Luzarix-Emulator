// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Decoding of LVMP requests on the server path: a batch of touches (the busiest method during
//! automation) and a request without params.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use luz_control::protocol::decode_request;

const TOUCH_BATCH: &[u8] = br#"{"jsonrpc":"2.0","id":1201,"request_id":"engine-1201","method":"input.touch","params":{"events":[
{"action":"down","pointer":0,"x":120,"y":900},{"action":"move","pointer":0,"x":140,"y":880},
{"action":"move","pointer":0,"x":160,"y":860},{"action":"move","pointer":0,"x":180,"y":840},
{"action":"move","pointer":0,"x":200,"y":820},{"action":"move","pointer":0,"x":220,"y":800},
{"action":"move","pointer":0,"x":240,"y":780},{"action":"move","pointer":0,"x":260,"y":760},
{"action":"move","pointer":0,"x":280,"y":740},{"action":"up","pointer":0,"x":300,"y":720}]}}"#;

const STATUS: &[u8] =
    br#"{"jsonrpc":"2.0","id":7,"request_id":"engine-0007","method":"vm.status"}"#;

fn lvmp_decode(criterion: &mut Criterion) {
    criterion.bench_function("lvmp_decode/input.touch x10", |bencher| {
        bencher.iter(|| decode_request(black_box(TOUCH_BATCH)))
    });
    criterion.bench_function("lvmp_decode/vm.status", |bencher| {
        bencher.iter(|| decode_request(black_box(STATUS)))
    });
}

criterion_group!(benches, lvmp_decode);
criterion_main!(benches);
