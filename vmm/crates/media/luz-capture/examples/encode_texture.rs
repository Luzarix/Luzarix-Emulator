// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Encodes a GPU device's screen straight from its frame ring's shared textures (stage A9, WU-A9-03): a texture
//! consumer waits for each frame's fence on the GPU, converts RGBA → NV12 with the Direct3D 11 video processor and
//! gives the NV12 texture to the hardware encoder; no pixel goes through the CPU.
//!
//!     cargo run --release -p luz-capture --example encode_texture -- RING SECONDS OUT.h264 [FPS] [BITRATE]
//!
//! RING is the device's ring name (`Local\luzarix-frames-<device id>-0`); the device must render on the GPU.

use std::process::ExitCode;

#[cfg(windows)]
mod spike {
    use std::fs::File;
    use std::io::Write;
    use std::time::{Duration, Instant};

    use luz_frames::FrameReader;
    use luz_platform::media::Codec;
    use luz_platform::media::encoder::{Encoder, Settings, Which};
    use luz_platform::media::nv12::{Nv12Converter, video_device};
    use luz_platform::media::textures::SharedTextures;

    const NV12_POOL: usize = 4;
    const TEXTURES_WAIT: Duration = Duration::from_secs(15);

    #[derive(Default)]
    struct Stats {
        frames: u64,
        bytes: usize,
        keys: u32,
        submit: Duration,
        worst: Duration,
    }

    impl Stats {
        fn report(&self, encoder: &str, settings: &Settings, elapsed: f64) -> String {
            format!(
                "encoder {encoder} (textures) {}x{} @{}: {} frames in {elapsed:.1} s ({:.1} fps), key frames {}, \
                 {:.0} kbit/s, wait + convert + encode {:.2} ms, worst {:.2} ms per frame",
                settings.width,
                settings.height,
                settings.fps,
                self.frames,
                self.frames as f64 / elapsed,
                self.keys,
                self.bytes as f64 * 8.0 / elapsed / 1000.0,
                self.submit.as_secs_f64() * 1000.0 / self.frames.max(1) as f64,
                self.worst.as_secs_f64() * 1000.0,
            )
        }
    }

    /// The ring's shared textures once the VM announces them.
    fn texture_set(reader: &FrameReader) -> Result<luz_frames::TextureSet, String> {
        let waited = Instant::now();
        loop {
            if let Some(set) = reader.textures() {
                return Ok(set);
            }
            if waited.elapsed() > TEXTURES_WAIT {
                return Err("the ring shares no textures (is the device on the GPU?)".into());
            }
            reader.wait(0, Duration::from_millis(100));
        }
    }

    pub fn run(args: &[String]) -> Result<String, String> {
        let [ring, seconds, out, rest @ ..] = args else {
            return Err("usage: encode_texture RING SECONDS OUT.h264 [FPS] [BITRATE]".into());
        };
        let seconds: u64 = seconds.parse().map_err(|_| "SECONDS is a number")?;
        let fps: u32 = rest.first().and_then(|v| v.parse().ok()).unwrap_or(30);
        let bitrate: u32 = rest
            .get(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(4_000_000);
        let mut reader = FrameReader::open(ring).map_err(|e| format!("{ring}: {e}"))?;
        reader.subscribe_textures().map_err(|e| e.to_string())?;
        let set = texture_set(&reader)?;
        let device = video_device(set.adapter_luid)?;
        let textures = SharedTextures::open_on(&device, ring, set.count)?;
        let (width, height) = textures.size();
        let mut converter = Nv12Converter::new(&device, width, height, NV12_POOL)?;
        let settings = Settings {
            codec: Codec::H264,
            width,
            height,
            fps,
            bitrate,
            gop: fps * 2,
        };
        let mut encoder = Encoder::open(&settings, Which::Any, Some(&device))?;
        let mut file = File::create(out).map_err(|e| e.to_string())?;
        let (mut stats, mut seen) = (Stats::default(), 0u64);
        let interval = Duration::from_secs(1) / fps;
        let started = Instant::now();
        let mut next = started;
        while started.elapsed() < Duration::from_secs(seconds) {
            reader.wait(seen, interval);
            let Some(meta) = reader.newest() else {
                continue;
            };
            let Some(index) = meta.texture else {
                continue;
            };
            if Instant::now() < next {
                continue;
            }
            (next, seen) = (next + interval, meta.frame);
            let t0 = Instant::now();
            textures.wait(meta.fence_value)?;
            let texture = textures.texture(index).ok_or("no such texture")?;
            let nv12 = converter.convert(texture)?;
            for unit in encoder.encode_texture(&nv12, meta.time_us, stats.frames == 0)? {
                stats.keys += u32::from(Codec::H264.is_key(&unit.data));
                stats.bytes += unit.data.len();
                file.write_all(&unit.data).map_err(|e| e.to_string())?;
            }
            let spent = t0.elapsed();
            stats.submit += spent;
            stats.worst = stats.worst.max(spent);
            stats.frames += 1;
        }
        Ok(stats.report(&encoder.name, &settings, started.elapsed().as_secs_f64()))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    let result = spike::run(&args);
    #[cfg(not(windows))]
    let result: Result<String, String> = Err(format!(
        "texture frames are a Windows path ({} args)",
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
