// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The keys and the mouse a key map takes from the screen window (ADR 0042): they are told to the window's web view,
//! which answers with touches, and are not typed into Android. While `look` runs, the mouse is held in the middle of the
//! screen, hidden, and its movement is read as raw input; Escape lets it go.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_REMOVE, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ClipCursor, GetClientRect, KillTimer, SetCursor, SetTimer, WM_CHAR, WM_DESTROY, WM_INPUT, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

use crate::screen::mapping::Geometry;
use crate::screen::{KeyNotice, KeySink, keycodes};

/// The captured mouse's movement is told at most this often.
const LOOK_EVERY_MS: u32 = 8;
const LOOK_TIMER: usize = 1;

pub struct Keys {
    tell: KeySink,
    bound: RefCell<HashSet<String>>,
    /// Taken keys that are down (auto-repeat is not told).
    held: RefCell<HashSet<String>>,
    locked: Cell<bool>,
    /// Movement of the captured mouse not told yet.
    moved: Cell<(i32, i32)>,
}

impl Keys {
    pub fn new(tell: KeySink) -> Keys {
        Keys {
            tell,
            bound: RefCell::default(),
            held: RefCell::default(),
            locked: Cell::new(false),
            moved: Cell::new((0, 0)),
        }
    }

    /// Takes these keys; none ends the map. The screen gets the keyboard when its window already has it.
    pub fn bind(&self, hwnd: HWND, keys: Vec<String>) {
        if keys.is_empty() {
            self.lock(hwnd, false);
            self.held.borrow_mut().clear();
        } else {
            // SAFETY: our own child window on its thread; never brings another window to the front.
            let _ = unsafe { SetFocus(Some(hwnd)) };
        }
        *self.bound.borrow_mut() = keys.into_iter().collect();
    }

    pub fn lock(&self, hwnd: HWND, locked: bool) {
        if self.locked.replace(locked) == locked {
            return;
        }
        self.moved.set((0, 0));
        // SAFETY: our own window on its thread; the clip and the registration are ended by the other branch.
        unsafe {
            if locked {
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let mut middle = POINT { x: client.right / 2, y: client.bottom / 2 };
                let _ = ClientToScreen(hwnd, &mut middle);
                let spot = RECT { left: middle.x, top: middle.y, right: middle.x + 1, bottom: middle.y + 1 };
                let _ = SetFocus(Some(hwnd));
                let _ = ClipCursor(Some(&spot));
                SetCursor(None);
                raw_mouse(Some(hwnd));
            } else {
                raw_mouse(None);
                let _ = ClipCursor(None);
                let _ = KillTimer(Some(hwnd), LOOK_TIMER);
            }
        }
    }

    /// The window's answer to a message the map takes; `None`: the window handles it as without a map.
    pub fn message(&self, hwnd: HWND, geometry: Geometry, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        let button = |name: &str, down: bool| self.press(name, down).then_some(LRESULT(0));
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if self.locked.get() && wparam.0 == usize::from(VK_ESCAPE.0) {
                    self.lock(hwnd, false);
                    (self.tell)(KeyNotice::Released);
                    return Some(LRESULT(0));
                }
                keycodes::of_message(lparam.0).and_then(|code| button(code, true))
            }
            WM_KEYUP | WM_SYSKEYUP => keycodes::of_message(lparam.0).and_then(|code| button(code, false)),
            // The characters of a taken key are not typed.
            WM_CHAR | WM_SYSCHAR => keycodes::of_message(lparam.0)
                .filter(|code| self.bound.borrow().contains(*code))
                .map(|_| LRESULT(0)),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.mouse(hwnd, "MouseLeft", true),
            WM_RBUTTONDOWN => self.mouse(hwnd, "MouseRight", true),
            WM_MBUTTONDOWN => self.mouse(hwnd, "MouseMiddle", true),
            WM_LBUTTONUP => self.mouse(hwnd, "MouseLeft", false),
            WM_RBUTTONUP => self.mouse(hwnd, "MouseRight", false),
            WM_MBUTTONUP => self.mouse(hwnd, "MouseMiddle", false),
            WM_INPUT => {
                self.moved_by(hwnd, lparam);
                None
            }
            WM_TIMER if wparam.0 == LOOK_TIMER => {
                self.tell_movement(hwnd, geometry);
                Some(LRESULT(0))
            }
            WM_SETCURSOR if self.locked.get() => {
                // SAFETY: hides the cursor over our own window.
                unsafe { SetCursor(None) };
                Some(LRESULT(1))
            }
            WM_KILLFOCUS => {
                self.blur(hwnd);
                None
            }
            WM_DESTROY => {
                self.lock(hwnd, false);
                None
            }
            _ => None,
        }
    }

    /// `true` when the key or button is taken (also an up of one taken before the map changed).
    fn press(&self, name: &str, down: bool) -> bool {
        let taken = if down {
            self.bound.borrow().contains(name)
        } else {
            self.held.borrow().contains(name)
        };
        if !taken {
            return false;
        }
        let changed = if down {
            self.held.borrow_mut().insert(name.into())
        } else {
            self.held.borrow_mut().remove(name)
        };
        if changed {
            (self.tell)(KeyNotice::Key { code: name.into(), down });
        }
        true
    }

    fn mouse(&self, hwnd: HWND, name: &str, down: bool) -> Option<LRESULT> {
        if !self.press(name, down) {
            // While the mouse is captured, an untaken button does nothing: the pointer is nowhere on the picture.
            return self.locked.get().then_some(LRESULT(0));
        }
        // SAFETY: capture and focus of our own window on its thread.
        unsafe {
            if down {
                SetCapture(hwnd);
                let _ = SetFocus(Some(hwnd));
            } else {
                let _ = ReleaseCapture();
            }
        }
        Some(LRESULT(0))
    }

    fn moved_by(&self, hwnd: HWND, lparam: LPARAM) {
        if !self.locked.get() {
            return;
        }
        let mut input = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: the buffer is a RAWINPUT and `size` its length; the handle is the one of this message.
        let read = unsafe {
            GetRawInputData(
                HRAWINPUT(lparam.0 as *mut _),
                RID_INPUT,
                Some((&raw mut input).cast()),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if read == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
            return;
        }
        // SAFETY: the type says the union holds the mouse.
        let mouse = unsafe { input.data.mouse };
        if mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 {
            return;
        }
        let (x, y) = self.moved.get();
        if (x, y) == (0, 0) {
            // SAFETY: a timer of our own window.
            unsafe { SetTimer(Some(hwnd), LOOK_TIMER, LOOK_EVERY_MS, None) };
        }
        self.moved.set((x + mouse.lLastX, y + mouse.lLastY));
    }

    fn tell_movement(&self, hwnd: HWND, geometry: Geometry) {
        // SAFETY: our own timer.
        let _ = unsafe { KillTimer(Some(hwnd), LOOK_TIMER) };
        let (x, y) = self.moved.replace((0, 0));
        if (x, y) != (0, 0) {
            let (dx, dy) = (
                f64::from(x) / f64::from(geometry.view_width.max(1)),
                f64::from(y) / f64::from(geometry.view_height.max(1)),
            );
            (self.tell)(KeyNotice::Look { dx, dy });
        }
    }

    fn blur(&self, hwnd: HWND) {
        if self.locked.get() {
            self.lock(hwnd, false);
            (self.tell)(KeyNotice::Released);
        }
        self.held.borrow_mut().clear();
        if !self.bound.borrow().is_empty() {
            (self.tell)(KeyNotice::Blur);
        }
    }
}

/// Raw input of the mouse to `target`; `None` ends it.
fn raw_mouse(target: Option<HWND>) {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: if target.is_some() { Default::default() } else { RIDEV_REMOVE },
        hwndTarget: target.unwrap_or_default(),
    };
    // SAFETY: one device description with its size.
    let _ = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
}
