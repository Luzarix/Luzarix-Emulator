// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text of the Windows clipboard: Ctrl+V in the screen window takes it to the device, a text copied on the device
//! comes back (ADR 0035). Nothing of it is logged.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

/// `CF_UNICODETEXT`.
const UNICODE_TEXT: u32 = 13;

pub fn text(owner: HWND) -> Option<String> {
    // SAFETY: the clipboard is opened and closed here; the locked memory is read up to its NUL
    // terminator (CF_UNICODETEXT is NUL-terminated) and unlocked before the clipboard is closed.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let text = GetClipboardData(UNICODE_TEXT).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let start = GlobalLock(memory) as *const u16;
            if start.is_null() {
                return None;
            }
            let mut length = 0;
            while *start.add(length) != 0 {
                length += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(start, length));
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

/// Puts `text` on the clipboard. Call on the thread of `owner`. A clipboard another program holds keeps its text.
pub fn set_text(owner: HWND, text: &str) {
    let units = to_units(text);
    // SAFETY: the block is as long as the units it gets, and unlocked before the clipboard takes it over; a block
    // the clipboard refuses is freed by us. The clipboard is opened and closed here.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else { return };
        let target = GlobalLock(memory) as *mut u16;
        if !target.is_null() {
            std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
            let _ = GlobalUnlock(memory);
            if OpenClipboard(Some(owner)).is_ok() {
                let taken = EmptyClipboard().is_ok()
                    && SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))).is_ok();
                let _ = CloseClipboard();
                if taken {
                    return;
                }
            }
        }
        let _ = GlobalFree(Some(memory));
    }
}

/// UTF-16 with Windows' line ends and the NUL that ends a `CF_UNICODETEXT`.
fn to_units(text: &str) -> Vec<u16> {
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    text.encode_utf16().filter(|unit| *unit != 0).chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_get_windows_line_ends() {
        assert_eq!(String::from_utf16_lossy(&to_units("a\nb\r\nc")), "a\r\nb\r\nc\0");
    }
}
