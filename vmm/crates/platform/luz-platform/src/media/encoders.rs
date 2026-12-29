// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The hardware encoders of this computer that really run (ADR 0048): the system lists some whose driver then refuses, or
//! that belong to another graphics card. Each is started with a frame, and the first that gives a key frame is the one.

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};

use super::codec::Codec;
use super::encoder::{Encoder, Settings, Which, begin};
use super::mft::candidates;
use super::nv12::{nv12_texture, video_device};
use super::session::Session;

/// A size and a rate every encoder takes.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const FPS: u32 = 30;
/// How long an encoder may take for its first picture.
const FIRST: Duration = Duration::from_secs(3);
const NEXT: Duration = Duration::from_millis(5);

/// An encoder that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// For [`Which::Hardware`], in this and in other processes.
    pub id: String,
    /// For people.
    pub name: String,
}

/// The hardware encoder of `codec` that takes the textures of the graphics card `adapter` (its LUID), or, without one,
/// pictures of the processor.
pub fn find(adapter: Option<u64>, codec: Codec) -> Result<Found, String> {
    begin()?;
    let settings = Settings {
        codec,
        width: WIDTH,
        height: HEIGHT,
        fps: FPS,
        bitrate: 1_000_000,
        gop: 2 * FPS,
    };
    let frame = Frame::of(adapter)?;
    let mut refused = format!("no hardware {} encoder", codec.name());
    for candidate in candidates(&codec.format().0, true)? {
        match gives_a_picture(&settings, &candidate.id, &frame) {
            Ok(()) => {
                return Ok(Found {
                    id: candidate.id,
                    name: candidate.name,
                });
            }
            Err(error) => refused = format!("{} does not run: {error}", candidate.name),
        }
    }
    Err(refused)
}

/// The software encoder of H.264, by its name.
pub fn software() -> Result<String, String> {
    let _session = Session::start()?;
    let first = candidates(&Codec::H264.format().0, false)?
        .into_iter()
        .next();
    let first = first.ok_or("this Windows has no H.264 encoder")?;
    Ok(first.name)
}

/// The picture an encoder is started with.
enum Frame {
    Texture(ID3D11Device, ID3D11Texture2D),
    Grey(Vec<u8>),
}

impl Frame {
    fn of(adapter: Option<u64>) -> Result<Frame, String> {
        let Some(luid) = adapter else {
            return Ok(Frame::Grey(vec![128; (WIDTH * HEIGHT * 3 / 2) as usize]));
        };
        let device = video_device(luid)?;
        let texture = nv12_texture(&device, WIDTH, HEIGHT)?;
        Ok(Frame::Texture(device, texture))
    }
}

/// Encodes `frame` until the first picture is there, which has to be a key frame that can be read alone.
fn gives_a_picture(settings: &Settings, id: &str, frame: &Frame) -> Result<(), String> {
    let device = match frame {
        Frame::Texture(device, _) => Some(device),
        Frame::Grey(_) => None,
    };
    let mut encoder = Encoder::open(settings, Which::Hardware(id), device)?;
    let (end, mut first) = (Instant::now() + FIRST, true);
    loop {
        let units = match frame {
            Frame::Texture(_, texture) => encoder.encode_texture(texture, 0, first)?,
            Frame::Grey(pixels) => encoder.encode(pixels, 0, first)?,
        };
        if let Some(unit) = units.first() {
            return if settings.codec.is_key(&unit.data) {
                Ok(())
            } else {
                Err("its first picture cannot be read alone".into())
            };
        }
        if Instant::now() > end {
            return Err("it gives no picture".into());
        }
        first = false;
        thread::sleep(NEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxgi::preferred_luid;
    use crate::media::{Unit, rgbx_to_nv12};

    const START_US: u64 = 5_000_000;

    /// Pictures that move: 30 of them, 33 ms apart, key frames asked for at the first and the 20th.
    fn film(codec: Codec, id: &str) -> Vec<Unit> {
        let settings = Settings {
            codec,
            width: 320,
            height: 240,
            fps: 30,
            bitrate: 1_000_000,
            gop: 600,
        };
        let mut encoder = Encoder::open(&settings, Which::Hardware(id), None).unwrap();
        let mut units = Vec::new();
        for i in 0..30usize {
            let pixel = |at: usize| ((at / 4 + at / 1280 + i * 8) % 256) as u8;
            let picture: Vec<u8> = (0..320 * 240 * 4).map(pixel).collect();
            let nv12 = rgbx_to_nv12(&picture, 320, 240, 320 * 4);
            units.extend(
                encoder
                    .encode(&nv12, START_US + 33_000 * i as u64, i % 20 == 0)
                    .unwrap(),
            );
        }
        // The last one does not wait for a picture that may never come.
        let end = Instant::now() + FIRST;
        while encoder.busy() && Instant::now() < end {
            units.extend(encoder.ready().unwrap());
            thread::sleep(NEXT);
        }
        units
    }

    /// Where the computer has the encoder: what it lists also runs, and gives a key frame when it is asked for one.
    #[test]
    fn an_encoder_that_is_found_gives_key_frames_on_request() {
        for codec in Codec::ALL {
            let started = Instant::now();
            let found = match find(None, codec) {
                Ok(found) => found,
                Err(reason) => {
                    println!("{}: {reason}", codec.name());
                    continue;
                }
            };
            println!("{}: {found:?} after {:?}", codec.name(), started.elapsed());
            let units = film(codec, &found.id);
            let sizes: Vec<usize> = units.iter().map(|unit| unit.data.len()).collect();
            println!("{sizes:?}");
            assert_eq!(units.len(), 30, "{}", codec.name());
            let keys = units.iter().map(|unit| codec.is_key(&unit.data));
            let at: Vec<usize> = (0..)
                .zip(keys)
                .filter(|(_, key)| *key)
                .map(|(i, _)| i)
                .collect();
            assert_eq!(at, [0, 20], "{}", codec.name());
            // Each has the time of its own picture, also when it came with a later one.
            let times: Vec<u64> = units.iter().map(|unit| unit.time_us).collect();
            let shown: Vec<u64> = (0..30).map(|i| START_US + 33_000 * i).collect();
            assert_eq!(times, shown);
        }
    }

    /// On the graphics card of the computer: the encoders of its textures.
    #[test]
    fn encoders_of_an_adapter_take_its_textures() {
        let Some(luid) = preferred_luid() else {
            return;
        };
        for codec in Codec::ALL {
            println!("{}: {:?}", codec.name(), find(Some(luid), codec));
        }
        assert!(find(Some(u64::MAX), Codec::H264).is_err());
    }

    /// The one of the processor: each picture at once, in order and with its own time.
    #[test]
    fn the_software_encoder_holds_no_picture_back() {
        if software().is_err() {
            return; // a Windows without Media Foundation
        }
        let settings = Settings {
            codec: Codec::H264,
            width: WIDTH,
            height: HEIGHT,
            fps: FPS,
            bitrate: 1_000_000,
            gop: 60,
        };
        let mut encoder = Encoder::open(&settings, Which::Software, None).unwrap();
        // Frames come when the screen changes, not at the rate of the settings.
        let shown: Vec<u64> = (0..12).map(|n| 5_000_000 + n * n * 40_000).collect();
        let mut times = Vec::new();
        for (n, &at) in shown.iter().enumerate() {
            let nv12 = vec![(n * 16) as u8; (WIDTH * HEIGHT * 3 / 2) as usize];
            let units = encoder.encode(&nv12, at, false).unwrap();
            times.extend(units.iter().map(|unit| unit.time_us));
        }
        assert_eq!(times, shown);
    }

    #[test]
    fn an_encoder_nobody_has_is_refused() {
        let settings = Settings {
            codec: Codec::Hevc,
            width: WIDTH,
            height: HEIGHT,
            fps: FPS,
            bitrate: 1_000_000,
            gop: 60,
        };
        let refused = |which| Encoder::open(&settings, which, None).err();
        if begin().is_err() {
            return; // a Windows without Media Foundation says so before
        }
        for which in [Which::Hardware("nobody"), Which::Software] {
            assert_eq!(refused(which).unwrap(), "no hardware HEVC encoder");
        }
    }
}
