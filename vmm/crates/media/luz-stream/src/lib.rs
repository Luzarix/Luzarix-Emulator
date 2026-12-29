// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device's screen sent to a WHIP server (ADR 0023, `docs/stream.md`): the device's frame ring → NV12 → H.264, HEVC or
//! AV1 encoder (ADR 0048) → WebRTC (`str0m`, sans-IO) on one UDP socket. One thread per stream; the service
//! (`luz-server`) owns the streams and reports their [`Update`]s as `stream.state` events.

#![forbid(unsafe_code)]

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

pub use address::{Server, origin};
pub use luz_platform::media::Codec;
use stats::Stats;

mod address;
#[cfg(windows)]
mod codecs;
pub mod encoders;
// Fed by the pipeline too.
#[cfg_attr(not(windows), allow(dead_code))]
mod packets;
#[cfg(windows)]
mod pipeline;
#[cfg(windows)]
mod reach;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod source;
// Fed by the pipeline, which runs on Windows only for now.
#[cfg_attr(not(windows), allow(dead_code))]
mod stats;
#[cfg(windows)]
mod tracks;
#[cfg(windows)]
mod whip;

/// The frame ring of a device's display 0, which a stream reads (`docs/frames.md`).
pub fn ring(device_id: &str) -> String {
    luz_frames::ring_name(device_id, 0)
}

/// What a stream sends where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The device's frame ring (`Local\luzarix-frames-<device>-0`).
    pub ring: String,
    /// The WHIP endpoint.
    pub url: String,
    /// Its bearer token.
    pub token: Option<String>,
    /// The only address the stream talks to, wherever the endpoint's name or its answers point (ADR 0044); `None`: any.
    pub only: Option<IpAddr>,
    /// The codec of the picture; `None`: the server chooses among those this computer has a hardware encoder for, and H.264.
    pub codec: Option<Codec>,
    pub fps: u32,
    /// Bits per second.
    pub bitrate: u32,
    /// Where the device gives its sound (`audio.listen`); `None`: the picture alone.
    pub sound: Option<String>,
}

/// Why a stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Stopped,
    DeviceStopped,
    Server,
    Error,
}

/// A step of a stream's life, in order: `Source`, `Live`, then `Ended` (also without the others); `NoSound` at any time
/// between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// The frame source is open, and the encoder of the codec the server chose.
    Source {
        textures: bool,
        codec: Codec,
        encoder: String,
        hardware: bool,
    },
    /// The WebRTC session is up: frames are sent.
    Live,
    /// The stream has no sound, or none any more, though it was asked for. The picture goes on.
    NoSound {
        reason: String,
    },
    Ended {
        end: End,
        error: Option<String>,
    },
}

/// A running stream; [`Stream::stop`] ends it, dropping it does not.
pub struct Stream {
    stop: Arc<AtomicBool>,
    stats: Arc<Stats>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    /// Starts the stream's thread; `on_update` is called from it.
    pub fn start(options: Options, on_update: impl Fn(Update) + Send + 'static) -> Stream {
        let (stop, stats) = (Arc::new(AtomicBool::new(false)), Arc::new(Stats::default()));
        let (flag, counters) = (stop.clone(), stats.clone());
        let thread = std::thread::Builder::new()
            .name("luz-stream".into())
            .spawn(move || {
                let (end, error) = run(&options, &flag, &counters, &on_update);
                on_update(Update::Ended { end, error });
            })
            .ok();
        Stream {
            stop,
            stats,
            thread,
        }
    }

    /// Asks the stream to end; its `Ended` update follows from its thread.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Frames sent so far.
    pub fn frames(&self) -> u64 {
        self.stats.frames()
    }

    /// (median, 95th percentile, frames covered) in microseconds from a frame's publication in the ring to its
    /// hand-over to WebRTC, over the last frames sent (`StreamInfo.latency`); `None` before the first frame.
    pub fn latency(&self) -> Option<(u32, u32, u32)> {
        self.stats.latency()
    }

    /// Whether its thread has ended.
    pub fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

#[cfg(windows)]
fn run(
    options: &Options,
    stop: &AtomicBool,
    stats: &Stats,
    on_update: &dyn Fn(Update),
) -> (End, Option<String>) {
    pipeline::run(options, stop, stats, on_update)
}

#[cfg(not(windows))]
fn run(
    options: &Options,
    _stop: &AtomicBool,
    _stats: &Stats,
    _on_update: &dyn Fn(Update),
) -> (End, Option<String>) {
    let message = format!(
        "streams are not available on this platform yet ({})",
        options.url
    );
    (End::Error, Some(message))
}
