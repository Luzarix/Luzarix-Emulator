// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device screen inside a device window: a native surface drawn straight from the VM's frame
//! ring (`lfr/1`, shared memory) — no encoding, no copy through the web view — with the mouse and the
//! keyboard going straight to the device.

pub mod keycodes;
pub mod mapping;
#[cfg(windows)]
mod windows;

use serde::{Deserialize, Serialize};

#[cfg(windows)]
pub use self::windows::{ScreenView, in_front, set_clipboard};

/// Placement of the screen in its window's client area, physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The device window's layout around the screen (CSS pixels, scaled by the window's monitor): the
/// window keeps `aspect` for the rest of its client area.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Frame {
    /// Device display width and height.
    #[serde(default)]
    pub aspect: (u32, u32),
    /// Title bar height.
    pub top: f64,
    /// Side bar width.
    pub right: f64,
}

/// Locks a device window to its device's proportions (`windows::frame`). Call on the UI thread.
#[cfg(windows)]
pub fn lock_frame(window: isize, frame: Frame) -> crate::error::AppResult<()> {
    self::windows::lock_frame(window, frame)
}

#[cfg(not(windows))]
pub fn lock_frame(_window: isize, _frame: Frame) -> crate::error::AppResult<()> {
    Ok(())
}

/// Reported to the device window once a second.
#[derive(Debug, Clone, Serialize)]
pub struct ScreenStats {
    /// A frame has been shown.
    pub live: bool,
    pub fps: f32,
    /// From the VM publishing a frame to its presentation.
    pub latency_ms: f32,
    pub error: Option<String>,
}

impl ScreenStats {
    pub fn failed(error: String) -> ScreenStats {
        ScreenStats { live: false, fps: 0.0, latency_ms: 0.0, error: Some(error) }
    }
}

pub type StatsSink = Box<dyn Fn(ScreenStats) + Send>;

/// Files dragged over the screen surface, shaped as the web view's own drag events.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DropNotice {
    Enter { paths: Vec<String> },
    Leave,
    Drop { paths: Vec<String> },
}

/// What the screen surface tells the window about the keys and the mouse a key map takes (ADR 0042).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum KeyNotice {
    /// A taken key (`KeyboardEvent.code`, `MouseLeft`, `MouseRight`, `MouseMiddle`) went down or up.
    Key { code: String, down: bool },
    /// The captured mouse moved, in fractions of the picture.
    Look { dx: f64, dy: f64 },
    /// Escape or the loss of the keyboard ended the capture of the mouse.
    Released,
    /// The surface lost the keyboard: every finger has to be lifted.
    Blur,
}

pub type KeySink = Box<dyn Fn(KeyNotice)>;

/// Hosts without the native screen yet (macOS: phase C of the emulator).
#[cfg(not(windows))]
pub struct ScreenView;

#[cfg(not(windows))]
impl ScreenView {
    pub fn open(
        _parent: isize,
        _ring: String,
        _device: (u32, u32),
        _input: std::sync::mpsc::Sender<crate::runtime::control::ControlCommand>,
        _stats: StatsSink,
        _drops: Box<dyn Fn(DropNotice)>,
        _keys: KeySink,
    ) -> crate::error::AppResult<ScreenView> {
        Err(crate::error::AppError::runtime("The device screen is not available on this system yet"))
    }

    pub fn set_bounds(&self, _bounds: Bounds) {}

    pub fn set_turns(&self, _turns: u8) {}

    pub fn set_keys(&self, _keys: Vec<String>) {}

    pub fn set_lock(&self, _locked: bool) {}

    pub fn at_fraction(&self, _x: f64, _y: f64) -> Option<(i32, i32)> {
        None
    }

    pub fn close(self) {}
}
