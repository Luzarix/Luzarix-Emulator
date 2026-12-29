// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device window keeps the device's proportions: its screen area (the client area without the title
//! bar on top and the side bar on the right) always has the display's aspect, so the picture fills it with
//! no bars, while the window is resized and when it opens. A subclass of the window answers WM_SIZING. When Android
//! turns its picture the screen area swaps its sides around the window's centre (`turning.rs`).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, WM_NCDESTROY,
    WM_SIZING, WMSZ_BOTTOM, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
};

use super::turning;
use crate::screen::Frame;

/// Id of our subclass of the device window.
const SUBCLASS: usize = 0x4C5A_4652;

/// Locks `window` to `frame` (again, with new values, if it is already locked) and resizes it to match.
/// Call on the window's thread.
pub fn lock(window: isize, frame: Frame) -> windows::core::Result<()> {
    let hwnd = HWND(window as *mut _);
    // SAFETY: the subclass data is a leaked `Frame` owned by the subclass: the previous one is freed here
    // when it is replaced, the last one at WM_NCDESTROY.
    unsafe {
        let mut previous = 0usize;
        let mut turned = false;
        if GetWindowSubclass(hwnd, Some(procedure), SUBCLASS, Some(&mut previous)).as_bool() && previous != 0 {
            let before = Box::from_raw(previous as *mut Frame);
            turned = turning::is_turn(before.aspect, frame.aspect);
        }
        let data = Box::into_raw(Box::new(frame)) as usize;
        SetWindowSubclass(hwnd, Some(procedure), SUBCLASS, data).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect)?;
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
        match turned.then(|| turning::work_area(hwnd)).flatten() {
            Some(work) => {
                let (top, right) = chrome(hwnd, &frame);
                let (extra_width, extra_height) = nonclient(hwnd);
                let around = (right + extra_width, top + extra_height);
                rect = turning::turned(rect, around, frame.aspect, work);
            }
            None => {
                fit(hwnd, &frame, &mut rect, WMSZ_BOTTOM);
                flags |= SWP_NOMOVE;
            }
        }
        SetWindowPos(hwnd, None, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, flags)
    }
}

/// Adjusts the window rectangle being sized from `edge` so the screen area keeps the display's aspect:
/// dragging the top or the bottom edge sets the width, any other edge or corner sets the height.
fn fit(hwnd: HWND, frame: &Frame, rect: &mut RECT, edge: u32) {
    let (top, right) = chrome(hwnd, frame);
    let (extra_width, extra_height) = nonclient(hwnd);
    let (aspect_width, aspect_height) = (i64::from(frame.aspect.0.max(1)), i64::from(frame.aspect.1.max(1)));
    let screen_width = i64::from(rect.right - rect.left) - extra_width - right;
    let screen_height = i64::from(rect.bottom - rect.top) - extra_height - top;
    if edge == WMSZ_TOP || edge == WMSZ_BOTTOM {
        let width = screen_height * aspect_width / aspect_height + right + extra_width;
        rect.right = rect.left + width as i32;
    } else {
        let height = (screen_width * aspect_height / aspect_width + top + extra_height) as i32;
        if edge == WMSZ_TOPLEFT || edge == WMSZ_TOPRIGHT {
            rect.top = rect.bottom - height;
        } else {
            rect.bottom = rect.top + height;
        }
    }
}

/// The title bar and the side bar in physical pixels of the window's monitor.
fn chrome(hwnd: HWND, frame: &Frame) -> (i64, i64) {
    // SAFETY: plain query on a live window.
    let scale = f64::from(unsafe { GetDpiForWindow(hwnd) }.max(96)) / 96.0;
    ((frame.top * scale).round() as i64, (frame.right * scale).round() as i64)
}

/// What the window rectangle has beyond the client area (none for the frameless device windows).
fn nonclient(hwnd: HWND) -> (i64, i64) {
    let (mut window, mut client) = (RECT::default(), RECT::default());
    // SAFETY: plain queries on a live window into local rectangles.
    unsafe {
        let _ = GetWindowRect(hwnd, &mut window);
        let _ = GetClientRect(hwnd, &mut client);
    }
    (
        i64::from((window.right - window.left) - client.right),
        i64::from((window.bottom - window.top) - client.bottom),
    )
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: `data` is the `Frame` `lock` leaked for this subclass; WM_SIZING's lparam is the RECT being
    // sized; the subclass is removed and its data freed once, at WM_NCDESTROY.
    unsafe {
        match message {
            WM_SIZING if data != 0 => {
                fit(hwnd, &*(data as *const Frame), &mut *(lparam.0 as *mut RECT), wparam.0 as u32);
                return LRESULT(1);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS);
                if data != 0 {
                    drop(Box::from_raw(data as *mut Frame));
                }
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}
