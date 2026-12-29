// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The cameras of one device (ADR 0038). The image's camera HAL asks for pictures over vsock (`luzarix-camera/1`,
//! `rom/packages/luzarix-camera`); this crate connects to it and sends what the user chose, to the back and the front
//! camera alike: a webcam of the computer, a still picture or a video. Without a choice the device draws a moving test
//! picture itself.
//!
//! A webcam is on only while it is chosen and an app uses a camera, and it is never chosen by itself: every start of a
//! device begins with the test picture.

#![forbid(unsafe_code)]

mod compose;
mod filming;
mod link;
mod state;
mod wire;

use std::path::PathBuf;
use std::sync::Arc;

use luz_platform::pictures::{self, Footage};
pub use luz_platform::pictures::{Webcam, webcams};

use state::{Shared, Shown};

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;
/// Hears the new state when something of it is different.
pub type OnChange = Arc<dyn Fn(Status) + Send + Sync>;
/// By how many quarter turns clockwise Android has turned the picture on the panel now.
pub type Turns = Arc<dyn Fn() -> u8 + Send + Sync>;

/// No side of a picture is longer: an app rarely asks for more, and every picture crosses to the device uncompressed.
const LONGEST: u32 = 1280;

/// What the cameras show.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Source {
    /// Drawn by the device itself.
    #[default]
    TestPicture,
    Webcam(Webcam),
    /// A still picture, shown whole.
    Image(PathBuf),
    /// Without its sound.
    Video {
        path: PathBuf,
        /// From the start again after the end; else its last picture stays.
        repeat: bool,
    },
}

impl Source {
    /// Pictures follow one another, so somebody has to read them while a camera is in use.
    fn moves(&self) -> bool {
        matches!(self, Source::Webcam(_) | Source::Video { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The device's cameras are connected.
    pub ready: bool,
    /// An app uses the back camera, the front one.
    pub back: bool,
    pub front: bool,
    pub source: Source,
    /// Why the source shows nothing now.
    pub problem: Option<String>,
}

pub struct Cameras {
    shared: Arc<Shared>,
}

impl Cameras {
    /// Connects to the device's cameras through `pipe` (`vsock-connect-9903` of crosvm) on a thread of its own, again and
    /// again until this value is dropped.
    pub fn start(
        pipe: &str,
        turns: Turns,
        log: Log,
        changed: OnChange,
    ) -> std::io::Result<Cameras> {
        let shared = Arc::new(Shared::new(turns, log, changed));
        link::start(pipe.to_string(), shared.clone())?;
        Ok(Cameras { shared })
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status()
    }

    /// An app of the device uses a camera.
    pub fn in_use(&self) -> bool {
        self.shared.lock().in_use()
    }

    /// Chooses what the cameras show, at once also in an app that uses one. A picture is read here and a video is tried,
    /// so what cannot be shown is refused; a webcam is not turned on yet.
    pub fn set_source(&self, source: Source) -> Result<(), String> {
        let shown = match &source {
            Source::TestPicture => Shown::Own,
            Source::Image(path) => Shown::Whole(Arc::new(pictures::still(path, LONGEST)?)),
            Source::Video { path, .. } => {
                let first = Footage::file(path, LONGEST)?.read()?;
                first.ok_or("the video has no picture")?;
                Shown::black()
            }
            Source::Webcam(_) => Shown::black(),
        };
        self.shared.choose(source, shown);
        filming::start(&self.shared);
        Ok(())
    }
}

impl Drop for Cameras {
    fn drop(&mut self) {
        self.shared.end();
    }
}

#[cfg(all(test, windows))]
#[path = "service_tests.rs"]
mod tests;
