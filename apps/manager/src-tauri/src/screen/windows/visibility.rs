// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether the device window shows its screen at all. A minimised or hidden window needs no frames, so the render
//! thread closes its ring reader while the window is away and the device can drop to its background rate (ADR 0022,
//! consumers' duty).

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, IsIconic, IsWindowVisible};

/// How often the window's state is read: frames come faster than that, and a window that is restored is
/// noticed within one period.
const PERIOD: Duration = Duration::from_millis(100);

/// The top-level window of `window` is on screen: visible and not minimised.
pub fn is_shown(window: HWND) -> bool {
    // SAFETY: plain queries of a window handle; a window that is gone answers false.
    unsafe {
        let root = GetAncestor(window, GA_ROOT);
        let root = if root.0.is_null() { window } else { root };
        IsWindowVisible(root).as_bool() && !IsIconic(root).as_bool()
    }
}

/// `is_shown`, read at most once per period.
pub struct Watch {
    window: HWND,
    checked: Instant,
    shown: bool,
}

impl Watch {
    pub fn new(window: HWND) -> Watch {
        Watch { window, checked: Instant::now(), shown: is_shown(window) }
    }

    pub fn shown(&mut self) -> bool {
        if self.checked.elapsed() >= PERIOD {
            self.shown = is_shown(self.window);
            self.checked = Instant::now();
        }
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_HIDE, SW_RESTORE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, ShowWindow,
        WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    /// A top-level window off screen, from the system's own `STATIC` class.
    fn window() -> HWND {
        // SAFETY: a new window of a system class; destroyed by the test.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("visibility test"),
                WS_OVERLAPPEDWINDOW,
                -32000,
                -32000,
                120,
                120,
                None,
                None,
                None,
                None,
            )
            .expect("a window")
        }
    }

    #[test]
    fn a_minimised_or_hidden_window_is_not_shown() {
        let window = window();
        assert!(!is_shown(window), "not shown yet");
        // SAFETY: our own window, on its thread; every state is shown without taking the focus.
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            assert!(is_shown(window));
            let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
            assert!(!is_shown(window), "minimised");
            let _ = ShowWindow(window, SW_RESTORE);
            assert!(is_shown(window), "restored");
            let _ = ShowWindow(window, SW_HIDE);
            assert!(!is_shown(window), "hidden");
            let _ = DestroyWindow(window);
        }
        assert!(!is_shown(window), "destroyed");
    }

    #[test]
    fn the_state_is_read_once_per_period() {
        let window = window();
        let mut watch = Watch::new(window);
        // SAFETY: as above.
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        assert!(!watch.shown(), "still the answer of the last read");
        std::thread::sleep(PERIOD + Duration::from_millis(20));
        assert!(watch.shown(), "read again after a period");
        // SAFETY: as above.
        unsafe {
            let _ = DestroyWindow(window);
        }
    }
}
