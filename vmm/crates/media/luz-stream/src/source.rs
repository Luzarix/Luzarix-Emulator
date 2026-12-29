// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The pictures of a stream and their encoder: shared textures of a GPU device, encoded on its graphics card, else the
//! pixels of the ring.

use std::time::{Duration, Instant};

use luz_frames::{FrameMeta, FrameReader};
use luz_platform::media::encoder::{Encoder, Settings, Which};
use luz_platform::media::nv12::{Nv12Converter, video_device};
use luz_platform::media::textures::SharedTextures;
use luz_platform::media::{Codec, Unit, rgbx_to_nv12};

use crate::encoders;

/// How long a GPU device's ring gets to announce its textures before the pixels are taken.
const TEXTURES_WAIT: Duration = Duration::from_secs(2);
const FIRST_FRAME_WAIT: Duration = Duration::from_secs(30);
const NV12_POOL: usize = 4;

pub enum Source {
    Textures {
        adapter: u64,
        textures: SharedTextures,
        converter: Nv12Converter,
    },
    Pixels {
        size: (u32, u32),
        pixels: Vec<u8>,
    },
}

impl Source {
    pub fn open(reader: &mut FrameReader) -> Result<Source, String> {
        let waited = Instant::now();
        while reader.textures().is_none() && waited.elapsed() < TEXTURES_WAIT {
            reader.wait(0, Duration::from_millis(100));
        }
        if let Some(set) = reader.textures() {
            reader.subscribe_textures().map_err(|e| e.to_string())?;
            let device = video_device(set.adapter_luid)?;
            let textures = SharedTextures::open_on(&device, reader.name(), set.count)?;
            let (width, height) = textures.size();
            return Ok(Source::Textures {
                adapter: set.adapter_luid,
                textures,
                converter: Nv12Converter::new(&device, width, height, NV12_POOL)?,
            });
        }
        reader.subscribe().map_err(|e| e.to_string())?;
        let first = first_frame(reader)?;
        Ok(Source::Pixels {
            size: (first.width, first.height),
            pixels: Vec::new(),
        })
    }

    /// The graphics card its textures are on.
    pub fn adapter(&self) -> Option<u64> {
        match self {
            Source::Textures { adapter, .. } => Some(*adapter),
            Source::Pixels { .. } => None,
        }
    }

    /// An encoder of these pictures; a key frame every 2 s.
    pub fn encoder(&self, codec: Codec, fps: u32, bitrate: u32) -> Result<Encoder, String> {
        let (width, height) = match self {
            Source::Textures { textures, .. } => textures.size(),
            Source::Pixels { size, .. } => *size,
        };
        let settings = Settings {
            codec,
            width,
            height,
            fps,
            bitrate,
            gop: fps * 2,
        };
        let device = match self {
            Source::Textures { converter, .. } => Some(converter.device()),
            Source::Pixels { .. } => None,
        };
        let hardware = encoders::hardware(self.adapter(), codec)
            .and_then(|found| Encoder::open(&settings, Which::Hardware(&found.id), device));
        if codec == Codec::H264 && device.is_none() {
            return hardware.or_else(|_| Encoder::open(&settings, Which::Software, None));
        }
        hardware
    }

    /// The units that are ready with `meta`, which is shown at `time_us`, or None when the frame was overwritten while read.
    pub fn encode(
        &mut self,
        encoder: &mut Encoder,
        reader: &FrameReader,
        meta: &FrameMeta,
        time_us: u64,
        key: bool,
    ) -> Result<Option<Vec<Unit>>, String> {
        match self {
            Source::Textures {
                textures,
                converter,
                ..
            } => {
                let Some(index) = meta.texture else {
                    return Ok(None);
                };
                textures.wait(meta.fence_value)?;
                let texture = textures.texture(index).ok_or("no such texture")?;
                let nv12 = converter.convert(texture)?;
                encoder.encode_texture(&nv12, time_us, key).map(Some)
            }
            Source::Pixels { pixels, .. } => {
                if meta.stride == 0 || !reader.copy_pixels(meta, pixels) {
                    return Ok(None);
                }
                let nv12 = rgbx_to_nv12(
                    pixels,
                    meta.width as usize,
                    meta.height as usize,
                    meta.stride as usize,
                );
                encoder.encode(&nv12, time_us, key).map(Some)
            }
        }
    }
}

fn first_frame(reader: &FrameReader) -> Result<FrameMeta, String> {
    let waited = Instant::now();
    loop {
        if let Some(meta) = reader.newest() {
            return Ok(meta);
        }
        if reader.closed() || waited.elapsed() > FIRST_FRAME_WAIT {
            return Err("the device published no frame".into());
        }
        reader.wait(0, Duration::from_millis(100));
    }
}
