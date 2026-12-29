// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Frame ring check from the consumer side: `texture_check <ring> <seconds> <out.rgba>`.
//!
//! Subscribes as a texture consumer when the writer shares GPU textures (lfr 1.1, else as a pixel consumer), counts
//! the frames and the publish → wake latency for `seconds`, then reads the newest frame (from its texture on the GPU
//! or from the slot) into `out.rgba` (rows of `width × 4` bytes) and once more with the textures open. Prints one
//! JSON line.

use std::time::{Duration, Instant};

use luz_frames::FrameReader;
use luz_platform::shared::monotonic_us;

struct Received {
    frames: u64,
    texture_only: u64,
    latency_us: u64,
    seconds: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, ring, seconds, out] = args.as_slice() else {
        println!("{{\"error\":\"usage: texture_check <ring> <seconds> <out.rgba>\"}}");
        std::process::exit(2);
    };
    let mut reader = match FrameReader::open(ring) {
        Ok(reader) => reader,
        Err(error) => {
            println!("{{\"error\":\"{error}\"}}");
            std::process::exit(1);
        }
    };
    let textures = subscribe(&mut reader);
    let received = receive(&reader, Duration::from_secs(seconds.parse().unwrap_or(10)));
    report(&mut reader, textures, &received, out);
}

/// A texture consumer when the writer shares textures (it creates them with the first GPU frame).
fn subscribe(reader: &mut FrameReader) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while reader.textures().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    let textures = reader.textures().is_some() && reader.subscribe_textures().is_ok();
    if !textures {
        let _ = reader.subscribe();
    }
    textures
}

fn receive(reader: &FrameReader, duration: Duration) -> Received {
    let start = Instant::now();
    let mut seen = reader.published();
    let mut received = Received {
        frames: 0,
        texture_only: 0,
        latency_us: 0,
        seconds: 0.0,
    };
    while start.elapsed() < duration {
        if !reader.wait(seen, Duration::from_millis(100)) {
            continue;
        }
        let Some(meta) = reader.newest() else {
            continue;
        };
        seen = meta.frame;
        received.frames += 1;
        received.texture_only += u64::from(meta.stride == 0 && meta.texture.is_some());
        received.latency_us += monotonic_us().saturating_sub(meta.time_us);
    }
    received.seconds = start.elapsed().as_secs_f64();
    received
}

fn report(reader: &mut FrameReader, textures: bool, received: &Received, out: &str) {
    let mut pixels = Vec::new();
    let newest = reader.newest();
    let start = Instant::now();
    let stride = newest.and_then(|meta| reader.read_pixels(&meta, &mut pixels));
    let read_ms = start.elapsed().as_secs_f64() * 1000.0;
    if stride.is_some() {
        let _ = std::fs::write(out, &pixels);
    }
    let start = Instant::now();
    let again = reader
        .newest()
        .and_then(|meta| reader.read_pixels(&meta, &mut Vec::new()));
    let again_ms = start.elapsed().as_secs_f64() * 1000.0;
    let (width, height) = newest.map_or((0, 0), |meta| (meta.width, meta.height));
    let frames = received.frames.max(1) as f64;
    println!(
        "{{\"textures\":{textures},\"frames\":{},\"texture_only_frames\":{},\"fps\":{:.1},\"latency_ms\":{:.2},\
         \"width\":{width},\"height\":{height},\"stride\":{},\"read_ms\":{read_ms:.1},\"read_again_ms\":{again_ms:.1},\
         \"read_again_ok\":{}}}",
        received.frames,
        received.texture_only,
        received.frames as f64 / received.seconds,
        received.latency_us as f64 / frames / 1000.0,
        stride.unwrap_or(0),
        again.is_some(),
    );
}
