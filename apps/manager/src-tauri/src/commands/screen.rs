// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of the device window's screen: attach the native screen, place it, detach it, save a
//! screenshot. They run on the UI thread (synchronous Tauri commands), as the screen window needs.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use luz_frames::{FrameReader, ring_name};
use tauri::{Emitter, State, WebviewWindow};

use crate::error::{AppError, AppResult};
use crate::screen::{self, Bounds, Frame, ScreenView};
use crate::service::views::device_view;
use crate::state::AppState;

/// Device window event with `ScreenStats`, once a second.
pub const EVENT_STATS: &str = "screen-stats";
/// Device window event with `DropNotice`: files over the screen itself, which the web view does not see.
pub const EVENT_DROP: &str = "screen-drop";
/// Device window event with `KeyNotice`: the keys and the mouse a key map takes.
pub const EVENT_KEY: &str = "screen-key";

#[tauri::command]
pub fn screen_attach(window: WebviewWindow, state: State<'_, AppState>, id: String, bounds: Bounds) -> AppResult<()> {
    let mut screens = state.screens.lock().map_err(|_| AppError::runtime("screens lock"))?;
    if let Some(screen) = screens.get(&id) {
        screen.set_bounds(bounds);
        return Ok(());
    }
    let profile = device_view(state.device(&id)?, &[]).profile;
    let input = state.control(&id)?;
    let parent = parent_window(&window)?;
    let target = window.clone();
    let stats = Box::new(move |stats| {
        let _ = target.emit_to(target.label(), EVENT_STATS, stats);
    });
    let target = window.clone();
    let drops = Box::new(move |notice| {
        let _ = target.emit_to(target.label(), EVENT_DROP, notice);
    });
    let target = window.clone();
    let keys = Box::new(move |notice| {
        let _ = target.emit_to(target.label(), EVENT_KEY, notice);
    });
    let ring = ring_name(&id, 0);
    let screen = ScreenView::open(parent, ring, (profile.width, profile.height), input, stats, drops, keys)?;
    screen.set_turns(state.watched.turns(&id));
    screen.set_bounds(bounds);
    screens.insert(id, screen);
    Ok(())
}

/// The device window reports its layout around the screen; the window then keeps the device's
/// proportions (no bars around the picture).
#[tauri::command]
pub fn device_frame(window: WebviewWindow, state: State<'_, AppState>, id: String, frame: Frame) -> AppResult<()> {
    let profile = device_view(state.device(&id)?, &[]).profile;
    let aspect = turned_size((profile.width, profile.height), state.watched.turns(&id));
    screen::lock_frame(parent_window(&window)?, Frame { aspect, ..frame })
}

#[tauri::command]
pub fn screen_bounds(state: State<'_, AppState>, id: String, bounds: Bounds) -> AppResult<()> {
    if let Some(screen) = state.screens.lock().map_err(|_| AppError::runtime("screens lock"))?.get(&id) {
        screen.set_bounds(bounds);
    }
    Ok(())
}

#[tauri::command]
pub fn screen_detach(state: State<'_, AppState>, id: String) -> AppResult<()> {
    detach(&state, &id);
    Ok(())
}

/// Stops and removes a device's screen (its window is closing or the device stopped).
pub fn detach(state: &AppState, id: &str) {
    let screen = state.screens.lock().ok().and_then(|mut screens| screens.remove(id));
    if let Some(screen) = screen {
        screen.close();
    }
}

#[cfg(windows)]
fn parent_window(window: &WebviewWindow) -> AppResult<isize> {
    window.hwnd().map(|hwnd| hwnd.0 as isize).map_err(|error| AppError::runtime(format!("No native window: {error}")))
}

#[cfg(not(windows))]
fn parent_window(_window: &WebviewWindow) -> AppResult<isize> {
    Err(AppError::runtime("The device screen is not available on this system yet"))
}

/// The upright picture's size for a panel of `size`.
fn turned_size(size: (u32, u32), turns: u8) -> (u32, u32) {
    if turns.is_multiple_of(2) { size } else { (size.1, size.0) }
}

/// RGBA rows of the panel → the upright picture (`docs/lvmp.md`, "Rotation and clipboard").
fn upright(pixels: Vec<u8>, size: (u32, u32), turns: u8) -> Vec<u8> {
    if turns.is_multiple_of(4) {
        return pixels;
    }
    let (width, height) = (size.0 as usize, size.1 as usize);
    let (out_width, out_height) = turned_size(size, turns);
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..out_height as usize {
        for x in 0..out_width as usize {
            let (from_x, from_y) = match turns % 4 {
                1 => (width - 1 - y, x),
                2 => (width - 1 - x, height - 1 - y),
                _ => (y, height - 1 - x),
            };
            out.extend_from_slice(&pixels[(from_y * width + from_x) * 4..][..4]);
        }
    }
    out
}

/// Saves the newest frame as PNG in `Pictures/Luzarix Emulator`; returns the file. Asynchronous: the
/// encoding never holds the UI thread.
#[tauri::command]
pub async fn screenshot(state: State<'_, AppState>, id: String) -> AppResult<String> {
    let name = state.device(&id)?.name.0;
    let (image, width, height) = grab(&id, state.watched.turns(&id))?;
    let folder = pictures().join("Luzarix Emulator");
    fs::create_dir_all(&folder)?;
    let path = folder.join(format!("{}-{}.png", file_safe(&name), timestamp()));
    write_png(BufWriter::new(File::create(&path)?), &image, width, height)?;
    Ok(path.to_string_lossy().into_owned())
}

/// The newest frame as PNG bytes: what the key map editor draws its items on, while the screen surface makes room.
#[tauri::command]
pub async fn screen_still(state: State<'_, AppState>, id: String) -> AppResult<tauri::ipc::Response> {
    let (image, width, height) = grab(&id, state.watched.turns(&id))?;
    let mut bytes = Vec::new();
    write_png(&mut bytes, &image, width, height)?;
    Ok(tauri::ipc::Response::new(bytes))
}

fn write_png(out: impl std::io::Write, image: &[u8], width: u32, height: u32) -> AppResult<()> {
    let mut encoder = png::Encoder::new(out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|error| AppError::runtime(error.to_string()))?;
    writer.write_image_data(image).map_err(|error| AppError::runtime(error.to_string()))
}

/// The newest frame, upright, as opaque RGBA rows.
fn grab(id: &str, turns: u8) -> AppResult<(Vec<u8>, u32, u32)> {
    let mut reader = FrameReader::open(&ring_name(id, 0)).map_err(|_| AppError::state("The screen is not on yet"))?;
    let mut pixels = Vec::new();
    // Pixels from the slot, or the frame's shared GPU texture read back (lfr 1.1).
    let (frame, stride) = (0..5)
        .find_map(|_| {
            reader.newest().and_then(|frame| reader.read_pixels(&frame, &mut pixels).map(|stride| (frame, stride)))
        })
        .ok_or_else(|| AppError::state("No frame to save yet"))?;
    let row = frame.width as usize * 4;
    let mut image = Vec::with_capacity(row * frame.height as usize);
    for line in pixels.chunks(stride as usize).take(frame.height as usize) {
        image.extend_from_slice(&line[..row]);
    }
    image.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
    let image = upright(image, (frame.width, frame.height), turns);
    let (width, height) = turned_size((frame.width, frame.height), turns);
    Ok((image, width, height))
}

fn pictures() -> PathBuf {
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Pictures")).unwrap_or_else(std::env::temp_dir)
}

fn file_safe(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect()
}

/// `YYYYMMDD-HHMMSS` (UTC).
fn timestamp() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_are_upright() {
        // A 3 × 2 panel whose pixels are their index.
        let panel: Vec<u8> = (0..6).flat_map(|index| [index; 4]).collect();
        let first = |turns| upright(panel.clone(), (3, 2), turns).chunks(4).map(|p| p[0]).collect::<Vec<_>>();
        assert_eq!(first(0), [0, 1, 2, 3, 4, 5]);
        assert_eq!(first(1), [2, 5, 1, 4, 0, 3]);
        assert_eq!(first(2), [5, 4, 3, 2, 1, 0]);
        assert_eq!(first(3), [3, 0, 4, 1, 5, 2]);
    }

    #[test]
    fn names_for_files() {
        assert_eq!(file_safe("Phone 1/2"), "Phone-1-2");
        assert_eq!(timestamp().len(), 15);
    }
}
