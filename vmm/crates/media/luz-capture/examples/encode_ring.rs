// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Encodes a running device's screen from its frame ring for a while and reports what it cost (encoder spike):
//!
//!     cargo run --release -p luz-capture --example encode_ring -- RING SECONDS OUT.h264 [FPS] [BITRATE]
//!
//! RING is the device's ring name (`Local\luzarix-frames-<device id>-0`). The Annex-B file plays in common players.

use std::process::ExitCode;

#[cfg(windows)]
mod spike {
    use std::fs::File;
    use std::io::Write;
    use std::time::{Duration, Instant};

    use luz_frames::{FrameMeta, FrameReader};
    use luz_platform::media::encoder::{Encoder, Settings, Which};
    use luz_platform::media::{Codec, rgbx_to_nv12};

    #[derive(Default)]
    struct Stats {
        frames: u64,
        bytes: usize,
        keys: u32,
        convert: Duration,
        encode: Duration,
        worst: Duration,
    }

    fn first_frame(reader: &FrameReader) -> FrameMeta {
        loop {
            if let Some(meta) = reader.newest() {
                return meta;
            }
            reader.wait(0, Duration::from_millis(100));
        }
    }

    /// Encodes the newest frame at most `fps` times a second for `seconds`, writing the access units to `file`.
    fn pump(
        reader: &FrameReader,
        encoder: &mut Encoder,
        file: &mut File,
        fps: u32,
        seconds: u64,
    ) -> Result<Stats, String> {
        let (mut stats, mut pixels, mut seen) = (Stats::default(), Vec::new(), 0u64);
        let interval = Duration::from_secs(1) / fps;
        let started = Instant::now();
        let mut next = started;
        while started.elapsed() < Duration::from_secs(seconds) {
            reader.wait(seen, interval);
            let Some(meta) = reader.newest() else {
                continue;
            };
            if Instant::now() < next || !reader.copy_pixels(&meta, &mut pixels) {
                continue;
            }
            (next, seen) = (next + interval, meta.frame);
            let t0 = Instant::now();
            let nv12 = rgbx_to_nv12(
                &pixels,
                meta.width as usize,
                meta.height as usize,
                meta.stride as usize,
            );
            let t1 = Instant::now();
            for unit in encoder.encode(&nv12, meta.time_us, stats.frames == 0)? {
                stats.keys += u32::from(Codec::H264.is_key(&unit.data));
                stats.bytes += unit.data.len();
                file.write_all(&unit.data).map_err(|e| e.to_string())?;
            }
            let t2 = Instant::now();
            stats.convert += t1 - t0;
            stats.encode += t2 - t1;
            stats.worst = stats.worst.max(t2 - t0);
            stats.frames += 1;
        }
        Ok(stats)
    }

    pub fn run(args: &[String]) -> Result<String, String> {
        let [ring, seconds, out, rest @ ..] = args else {
            return Err("usage: encode_ring RING SECONDS OUT.h264 [FPS] [BITRATE]".into());
        };
        let seconds: u64 = seconds.parse().map_err(|_| "SECONDS is a number")?;
        let fps: u32 = rest.first().and_then(|v| v.parse().ok()).unwrap_or(30);
        let bitrate: u32 = rest
            .get(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(4_000_000);
        let mut reader = FrameReader::open(ring).map_err(|e| format!("{ring}: {e}"))?;
        reader.subscribe().map_err(|e| e.to_string())?;
        let first = first_frame(&reader);
        let settings = Settings {
            codec: Codec::H264,
            width: first.width,
            height: first.height,
            fps,
            bitrate,
            gop: fps * 2,
        };
        let mut encoder = Encoder::open(&settings, Which::Any, None)?;
        let mut file = File::create(out).map_err(|e| e.to_string())?;
        let started = Instant::now();
        let stats = pump(&reader, &mut encoder, &mut file, fps, seconds)?;
        let elapsed = started.elapsed().as_secs_f64();
        let per = |d: Duration| d.as_secs_f64() * 1000.0 / stats.frames.max(1) as f64;
        Ok(format!(
            "encoder {} {}x{} @{fps}: {} frames in {elapsed:.1} s ({:.1} fps), key frames {}, {:.0} kbit/s, \
             convert {:.2} ms, encode {:.2} ms, worst {:.2} ms per frame",
            encoder.name,
            first.width,
            first.height,
            stats.frames,
            stats.frames as f64 / elapsed,
            stats.keys,
            stats.bytes as f64 * 8.0 / elapsed / 1000.0,
            per(stats.convert),
            per(stats.encode),
            stats.worst.as_secs_f64() * 1000.0,
        ))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    let result = spike::run(&args);
    #[cfg(not(windows))]
    let result: Result<String, String> = Err(format!(
        "the encoder of this host comes later ({} args)",
        args.len()
    ));
    match result {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
