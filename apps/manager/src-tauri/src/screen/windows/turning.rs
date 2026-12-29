// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where the device window goes when its picture turns: the screen area swaps its sides around the window's centre,
//! smaller when the monitor's work area has no room for it, and stays inside that area.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};

/// The new proportions lie the other way: the picture turned a quarter.
pub fn is_turn(before: (u32, u32), after: (u32, u32)) -> bool {
    (before.0 > before.1) != (after.0 > after.1)
}

/// The work area of the window's monitor.
pub fn work_area(window: HWND) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: a plain query into a local structure of the stated size.
    let known = unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info) };
    known.as_bool().then_some(info.rcWork)
}

/// The window rectangle after the turn. `around`: what the window has beside and above the screen area;
/// `aspect`: the upright picture's new width and height.
pub fn turned(window: RECT, around: (i64, i64), aspect: (u32, u32), work: RECT) -> RECT {
    let (old_width, old_height) = (i64::from(window.right - window.left), i64::from(window.bottom - window.top));
    let (aspect_width, aspect_height) = (i64::from(aspect.0.max(1)), i64::from(aspect.1.max(1)));
    // The old screen's height is the new one's width.
    let mut width = (old_height - around.1).max(1);
    let room = (i64::from(work.right - work.left) - around.0, i64::from(work.bottom - work.top) - around.1);
    width = width.min(room.0).min(room.1 * aspect_width / aspect_height).max(1);
    let height = width * aspect_height / aspect_width;
    let (outer_width, outer_height) = (width + around.0, height + around.1);
    let place = |centre: i64, size: i64, low: i32, high: i32| {
        (centre - size / 2).min(i64::from(high) - size).max(i64::from(low)) as i32
    };
    let left = place(i64::from(window.left) + old_width / 2, outer_width, work.left, work.right);
    let top = place(i64::from(window.top) + old_height / 2, outer_height, work.top, work.bottom);
    RECT { left, top, right: left + outer_width as i32, bottom: top + outer_height as i32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };

    fn sides(rect: RECT) -> (i32, i32, i32, i32) {
        (rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
    }

    #[test]
    fn the_screen_swaps_its_sides_around_the_centre() {
        assert!(is_turn((720, 1280), (1280, 720)) && !is_turn((720, 1280), (1080, 1920)));
        // A 450 × 800 screen with 52 beside and 36 above, in the middle of the monitor.
        let window = RECT { left: 709, top: 102, right: 1211, bottom: 938 };
        let landscape = turned(window, (52, 36), (1280, 720), WORK);
        assert_eq!(sides(landscape), (534, 277, 852, 486));
        let back = turned(landscape, (52, 36), (720, 1280), WORK);
        assert_eq!(sides(back), (709, 102, 502, 836));
    }

    #[test]
    fn the_window_stays_inside_the_work_area() {
        // At the right edge, on a monitor narrower than the turned screen.
        let window = RECT { left: 600, top: 0, right: 1112, bottom: 1040 };
        let narrow = RECT { left: 100, top: 0, right: 1100, bottom: 1040 };
        let rect = turned(window, (52, 36), (1280, 720), narrow);
        assert_eq!(sides(rect), (100, 236, 1000, 569));
    }
}
