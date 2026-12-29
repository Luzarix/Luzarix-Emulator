// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows screen view: the child window (`window.rs`) and its render thread, which waits on the frame
//! ring's event and presents every new frame (`renderer.rs`). While the device window is minimised or hidden
//! the thread keeps no ring reader (`visibility.rs`).

mod clipboard;
mod drop;
mod frame;
mod keys;
mod renderer;
mod turn;
mod turning;
mod visibility;
mod window;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use luz_frames::FrameReader;
use luz_platform::media::textures::SharedTextures;
use luz_platform::shared::monotonic_us;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetForegroundWindow, HWND_TOP, SW_SHOWNA, SWP_NOACTIVATE, SetWindowPos, ShowWindowAsync,
};

use super::mapping::Geometry;
use super::{Bounds, DropNotice, Frame, KeySink, ScreenStats, StatsSink};
use crate::error::{AppError, AppResult};
use crate::runtime::control::ControlCommand;

/// Whether `window` (or a child of it) has the keyboard: its top-level window is the foreground one.
pub fn in_front(window: isize) -> bool {
    // SAFETY: a plain query.
    let front = unsafe { GetForegroundWindow() };
    front.0 as isize == window
}

/// Puts `text` on the computer's clipboard. Call on the thread of `owner`.
pub fn set_clipboard(owner: isize, text: &str) {
    clipboard::set_text(HWND(owner as *mut _), text);
}

/// Locks the device window to the device's proportions.
pub fn lock_frame(window: isize, frame: Frame) -> AppResult<()> {
    frame::lock(window, frame).map_err(|error| AppError::runtime(format!("Could not size the window: {error}")))
}

pub struct ScreenView {
    hwnd: isize,
    stop: Arc<AtomicBool>,
    turns: Arc<AtomicU8>,
    render: Option<JoinHandle<()>>,
}

impl ScreenView {
    /// Creates the screen window in `parent` and starts drawing `ring`. Call on the UI thread.
    pub fn open(
        parent: isize,
        ring: String,
        device: (u32, u32),
        input: Sender<ControlCommand>,
        stats: StatsSink,
        drops: Box<dyn Fn(DropNotice)>,
        keys: KeySink,
    ) -> AppResult<ScreenView> {
        let geometry =
            Geometry { device_width: device.0, device_height: device.1, view_width: 1, view_height: 1, turns: 0 };
        let hwnd = window::create(HWND(parent as *mut _), geometry, input, keys)
            .map_err(|error| AppError::runtime(format!("Could not create the screen: {error}")))?;
        // Without it the screen only refuses dropped files; the rest of the window still takes them.
        if let Err(error) = drop::register(hwnd, drops) {
            crate::diag::log("screen", format!("no file drop on the screen: {error}"));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let raw = hwnd.0 as isize;
        let flag = stop.clone();
        let turns = Arc::new(AtomicU8::new(0));
        let turned = turns.clone();
        let render = thread::Builder::new()
            .name("screen-render".into())
            .spawn(move || render(raw, &ring, &flag, &turned, &stats))
            .map_err(|error| AppError::runtime(error.to_string()))?;
        Ok(ScreenView { hwnd: raw, stop, turns, render: Some(render) })
    }

    /// Android turned its picture: draw it upright and map the input accordingly. Call on the UI thread.
    pub fn set_turns(&self, turns: u8) {
        if let Some(state) = window::state(HWND(self.hwnd as *mut _)) {
            let mut geometry = state.geometry.get();
            geometry.turns = turns;
            state.geometry.set(geometry);
        }
        self.turns.store(turns, Ordering::Release);
    }

    /// The keys a key map takes from the device; none: every key is typed. Call on the UI thread.
    pub fn set_keys(&self, keys: Vec<String>) {
        let hwnd = HWND(self.hwnd as *mut _);
        if let Some(state) = window::state(hwnd) {
            state.keys.bind(hwnd, keys);
        }
    }

    /// Captures the mouse for a key map's `look`, or lets it go. Call on the UI thread.
    pub fn set_lock(&self, locked: bool) {
        let hwnd = HWND(self.hwnd as *mut _);
        if let Some(state) = window::state(hwnd) {
            state.keys.lock(hwnd, locked);
        }
    }

    /// The panel point under a point of the upright picture given in fractions of it.
    pub fn at_fraction(&self, x: f64, y: f64) -> Option<(i32, i32)> {
        window::state(HWND(self.hwnd as *mut _)).map(|state| state.geometry.get().at_fraction(x, y))
    }

    /// Places the screen window (physical pixels of the parent's client area). Call on the UI thread.
    pub fn set_bounds(&self, bounds: Bounds) {
        let hwnd = HWND(self.hwnd as *mut _);
        if let Some(state) = window::state(hwnd) {
            let mut geometry = state.geometry.get();
            geometry.view_width = bounds.width.max(1);
            geometry.view_height = bounds.height.max(1);
            state.geometry.set(geometry);
        }
        // SAFETY: our own child window, on its thread; above the web view (HWND_TOP).
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                bounds.x,
                bounds.y,
                bounds.width as i32,
                bounds.height as i32,
                SWP_NOACTIVATE,
            );
        }
    }

    /// Stops drawing and destroys the window. Call on the UI thread. The render thread is given a
    /// moment to finish (it checks the stop flag at least every 100 ms); the UI thread never waits on
    /// it for long, as DXGI may need this thread's message loop.
    pub fn close(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(render) = self.render.take() {
            let deadline = Instant::now() + CLOSE_WAIT;
            while !render.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
            if render.is_finished() {
                let _ = render.join();
            }
        }
        drop::revoke(HWND(self.hwnd as *mut _));
        // SAFETY: our own window, destroyed on its own thread; a render thread still running only
        // fails its next present.
        unsafe {
            let _ = DestroyWindow(HWND(self.hwnd as *mut _));
        }
    }
}

const CLOSE_WAIT: Duration = Duration::from_millis(400);
const RETRY: Duration = Duration::from_millis(250);
const WAIT: Duration = Duration::from_millis(100);

/// Opens the ring (it appears when the VM's display starts), then presents frames until stopped;
/// a closed ring (the VM ended or replaced it) is opened again. A device window that is minimised or hidden shows
/// nothing: the ring is closed, so the device sees no viewer (ADR 0022), and opened again when the window is back.
fn render(hwnd: isize, ring: &str, stop: &AtomicBool, turns: &AtomicU8, stats: &StatsSink) {
    let hwnd = HWND(hwnd as *mut _);
    let mut presenter = match renderer::Presenter::new(hwnd) {
        Ok(presenter) => presenter,
        Err(error) => {
            stats(ScreenStats::failed(format!("No Direct3D 11: {error}")));
            return;
        }
    };
    let mut shown = false;
    let mut visibility = visibility::Watch::new(hwnd);
    while !stop.load(Ordering::Acquire) {
        if !visibility.shown() {
            thread::sleep(WAIT);
            continue;
        }
        let mut reader = match FrameReader::open(ring) {
            Ok(reader) => reader,
            Err(_) => {
                thread::sleep(RETRY);
                continue;
            }
        };
        // A GPU-rendered device shares its frames as textures on our GPU (lfr 1.1): take them as a texture
        // consumer, so the VM reads no pixels back for us. Otherwise, pixels.
        let textures = shared_textures(&reader, &mut presenter, ring);
        let _ = match textures {
            Some(_) => reader.subscribe_textures(),
            None => reader.subscribe(),
        };
        let mut meter = Meter::new();
        let mut seen = 0;
        let mut drawn = turns.load(Ordering::Acquire);
        while !stop.load(Ordering::Acquire) && !reader.closed() && visibility.shown() {
            // A still picture that was turned is drawn again.
            let turned = turns.load(Ordering::Acquire);
            if turned != drawn {
                (drawn, seen) = (turned, 0);
            }
            presenter.set_turns(drawn);
            if !reader.wait(seen, WAIT) {
                meter.report(stats);
                continue;
            }
            let Some(frame) = reader.newest() else {
                continue;
            };
            seen = frame.frame;
            if textures.is_none() && frame.texture.is_some() && shared_textures(&reader, &mut presenter, ring).is_some()
            {
                break; // the VM started sharing textures: open the ring again as a texture consumer
            }
            let presented = match (&textures, frame.texture) {
                (Some(textures), Some(index)) => {
                    presenter.present_texture(textures, index, frame.fence_value).is_ok() && reader.still_valid(&frame)
                }
                _ if frame.stride > 0 => {
                    // SAFETY: the pointer covers the frame's slot in the mapped ring, which `reader` keeps
                    // mapped; a frame overwritten during the upload is detected below and not counted.
                    let result =
                        unsafe { presenter.present(reader.pixels(&frame), frame.width, frame.height, frame.stride) };
                    result.is_ok() && reader.still_valid(&frame)
                }
                _ => false,
            };
            if !presented {
                continue;
            }
            if !shown {
                shown = true;
                // SAFETY: asynchronous show; never waits for the UI thread (which may be joining us).
                unsafe {
                    let _ = ShowWindowAsync(hwnd, SW_SHOWNA);
                }
            }
            meter.frame(monotonic_us().saturating_sub(frame.time_us));
            meter.report(stats);
        }
    }
}

/// The ring's shared textures, opened on the presenter's device. Textures on another GPU (a laptop whose
/// discrete GPU renders, ADR 0018): the presenter moves to that GPU first; if it cannot, pixels.
fn shared_textures(reader: &FrameReader, presenter: &mut renderer::Presenter, ring: &str) -> Option<SharedTextures> {
    let set = reader.textures()?;
    if presenter.adapter_luid() != Some(set.adapter_luid) {
        presenter.release();
        *presenter = renderer::Presenter::on_adapter(presenter.hwnd(), set.adapter_luid).ok()?;
    }
    presenter.open_textures(ring, set.count).ok()
}

/// Frames per second and publish → present latency, reported once a second.
struct Meter {
    since: Instant,
    frames: u32,
    latency_us: u64,
    live: bool,
}

impl Meter {
    fn new() -> Meter {
        Meter { since: Instant::now(), frames: 0, latency_us: 0, live: false }
    }

    fn frame(&mut self, latency_us: u64) {
        self.frames += 1;
        self.latency_us += latency_us;
        self.live = true;
    }

    fn report(&mut self, stats: &StatsSink) {
        let elapsed = self.since.elapsed();
        if elapsed < Duration::from_secs(1) {
            return;
        }
        let fps = self.frames as f32 / elapsed.as_secs_f32();
        let latency_ms = if self.frames > 0 { self.latency_us as f32 / self.frames as f32 / 1000.0 } else { 0.0 };
        stats(ScreenStats { live: self.live, fps, latency_ms, error: None });
        self.since = Instant::now();
        self.frames = 0;
        self.latency_us = 0;
    }
}
