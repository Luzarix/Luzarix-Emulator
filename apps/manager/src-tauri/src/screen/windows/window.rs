// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The screen window: a native child of the device window, above its web view. It receives the mouse
//! and the keyboard directly (no round trip through the web view) and forwards them to the device's
//! control thread: left button → touch, wheel → swipe, right button → Back, middle button → Home,
//! keys → board keys, typed characters and Ctrl+V → text.

use std::cell::Cell;
use std::sync::Once;
use std::sync::mpsc::Sender;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DLGC_WANTALLKEYS, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, HMENU,
    IDC_HAND, LoadCursorW, MA_ACTIVATE, RegisterClassExW, SetCursor, SetWindowLongPtrW, WINDOW_EX_STYLE,
    WM_CAPTURECHANGED, WM_CHAR, WM_DESTROY, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT,
    WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS,
};
use windows::core::{PCWSTR, Result, w};

use super::clipboard;
use super::keys::Keys;
use crate::runtime::control::{ControlCommand, TouchAction, TouchEvent};
use crate::screen::KeySink;
use crate::screen::mapping::{self, Geometry, HostKey};

const CLASS: PCWSTR = w!("LuzarixEmulatorScreen");
const TOUCH_POINTER: u8 = 0;

/// What the window procedure needs; owned by the window (freed at WM_NCDESTROY).
pub struct WindowState {
    pub geometry: Cell<Geometry>,
    input: Sender<ControlCommand>,
    pressed: Cell<bool>,
    /// The device point of the last touch, where the contact lifts if the capture is lost.
    last: Cell<(i32, i32)>,
    /// The first half of a character beyond the Basic Multilingual Plane (an emoji), until its second `WM_CHAR`.
    high_surrogate: Cell<Option<u16>>,
    /// The keys and the mouse a key map takes.
    pub keys: Keys,
}

/// Creates the (hidden) screen window as a child of `parent`. Call on the parent's thread.
pub fn create(parent: HWND, geometry: Geometry, input: Sender<ControlCommand>, keys: KeySink) -> Result<HWND> {
    static REGISTER: Once = Once::new();
    // SAFETY: plain Win32 calls; the class name and the procedure live for the whole process.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassExW(&class);
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!(""),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            1,
            1,
            Some(parent),
            Some(HMENU::default()),
            Some(instance.into()),
            None,
        )?;
        let state = Box::new(WindowState {
            geometry: Cell::new(geometry),
            input,
            pressed: Cell::new(false),
            last: Cell::new((0, 0)),
            high_surrogate: Cell::new(None),
            keys: Keys::new(keys),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        Ok(hwnd)
    }
}

/// The window's state, while the window exists. Call on the window's thread only.
pub fn state<'a>(hwnd: HWND) -> Option<&'a WindowState> {
    // SAFETY: GWLP_USERDATA holds the box `create` leaked, freed only at WM_NCDESTROY on this thread.
    unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState).as_ref() }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0 as u32;
    ((value & 0xffff) as i16 as i32, (value >> 16) as i16 as i32)
}

fn touch(state: &WindowState, action: TouchAction, lparam: Option<LPARAM>) {
    let (x, y) = match lparam {
        Some(lparam) => {
            let (x, y) = point(lparam);
            state.geometry.get().to_device(x, y)
        }
        None => state.last.get(),
    };
    state.last.set((x, y));
    let _ = state.input.send(ControlCommand::Touch(TouchEvent { pointer: TOUCH_POINTER, action, x, y }));
}

fn host_key(key: VIRTUAL_KEY) -> Option<HostKey> {
    Some(match key {
        VK_RETURN => HostKey::Enter,
        VK_BACK => HostKey::Backspace,
        VK_DELETE => HostKey::Delete,
        VK_TAB => HostKey::Tab,
        VK_ESCAPE => HostKey::Escape,
        VK_LEFT => HostKey::Left,
        VK_RIGHT => HostKey::Right,
        VK_UP => HostKey::Up,
        VK_DOWN => HostKey::Down,
        VK_HOME => HostKey::Home,
        VK_END => HostKey::End,
        VK_PRIOR => HostKey::PageUp,
        VK_NEXT => HostKey::PageDown,
        _ => return None,
    })
}

fn key_down(hwnd: HWND, state: &WindowState, wparam: WPARAM) -> bool {
    let key = VIRTUAL_KEY(wparam.0 as u16);
    // SAFETY: plain query of the keyboard state of this thread.
    let control = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    if control && key.0 == u16::from(b'V') {
        if let Some(text) = clipboard::text(hwnd).filter(|text| !text.is_empty()) {
            let _ = state.input.send(ControlCommand::Paste(text));
        }
        return true;
    }
    match host_key(key) {
        Some(key) => {
            let _ = state.input.send(ControlCommand::Key(mapping::board_key(key).into()));
            true
        }
        None => false,
    }
}

extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(state) = state(hwnd) else {
        // SAFETY: default handling of a message of our window.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    if let Some(taken) = state.keys.message(hwnd, state.geometry.get(), message, wparam, lparam) {
        return taken;
    }
    // SAFETY (every unsafe call below): Win32 calls on our own window from its thread.
    match message {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => unsafe {
            SetCapture(hwnd);
            let _ = SetFocus(Some(hwnd));
            state.pressed.set(true);
            touch(state, TouchAction::Down, Some(lparam));
            LRESULT(0)
        },
        WM_MOUSEMOVE if state.pressed.get() => {
            touch(state, TouchAction::Move, Some(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => unsafe {
            if state.pressed.replace(false) {
                touch(state, TouchAction::Up, Some(lparam));
            }
            let _ = ReleaseCapture();
            LRESULT(0)
        },
        WM_CAPTURECHANGED if state.pressed.replace(false) => {
            touch(state, TouchAction::Up, None);
            LRESULT(0)
        }
        WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let key = if message == WM_RBUTTONDOWN { "KEY_BACK" } else { "KEY_HOMEPAGE" };
            let _ = state.input.send(ControlCommand::Key(key.into()));
            LRESULT(0)
        }
        WM_MOUSEWHEEL => unsafe {
            let notches = (wparam.0 >> 16) as u16 as i16 as i32;
            let (sx, sy) = point(lparam);
            let mut at = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut at);
            let geometry = state.geometry.get();
            let (x, y) = geometry.to_device(at.x, at.y);
            let (dx, dy) = geometry.downwards(notches * geometry.wheel_step() / 120);
            let _ = state.input.send(ControlCommand::Scroll { x, y, dx, dy });
            LRESULT(0)
        },
        WM_KEYDOWN if key_down(hwnd, state, wparam) => LRESULT(0),
        WM_CHAR => {
            let mut pending = state.high_surrogate.take();
            let character = mapping::utf16_char(&mut pending, wparam.0 as u16);
            state.high_surrogate.set(pending);
            if let Some(character) = character.filter(|c| mapping::typed(*c)) {
                let _ = state.input.send(ControlCommand::Text(character.to_string()));
            }
            LRESULT(0)
        }
        WM_GETDLGCODE => LRESULT(DLGC_WANTALLKEYS as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
        WM_SETCURSOR => unsafe {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            LRESULT(1)
        },
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => unsafe {
            let _ = ValidateRect(Some(hwnd), None);
            LRESULT(0)
        },
        WM_DESTROY => {
            super::drop::revoke(hwnd);
            LRESULT(0)
        }
        WM_NCDESTROY => unsafe {
            let raw = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut WindowState;
            if !raw.is_null() {
                drop(Box::from_raw(raw));
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        },
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}
