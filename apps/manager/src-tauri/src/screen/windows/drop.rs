// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Files dropped on the screen surface. The web view takes drops on its own windows only, and the screen lies above
//! it as a window of its own, so it has its own drop target. It reports what hangs over it and what was dropped; the
//! web interface decides what that means.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Ref, Result, implement};

use crate::screen::DropNotice;

#[implement(IDropTarget)]
struct Target {
    tell: Box<dyn Fn(DropNotice)>,
    /// The drag carries files.
    files: Cell<bool>,
}

/// Registers the screen window as a drop target. Call on the window's thread, where OLE is initialised.
pub fn register(hwnd: HWND, tell: Box<dyn Fn(DropNotice)>) -> Result<()> {
    let target: IDropTarget = Target { tell, files: Cell::new(false) }.into();
    // SAFETY: our own window on its thread; OLE keeps a reference until `revoke`.
    unsafe { RegisterDragDrop(hwnd, &target) }
}

/// Ends the registration; a window that has none is left as it is.
pub fn revoke(hwnd: HWND) {
    // SAFETY: our own window on its thread.
    let _ = unsafe { RevokeDragDrop(hwnd) };
}

/// The paths of the files a drag carries.
fn paths(data: Option<&IDataObject>) -> Vec<String> {
    let Some(data) = data else {
        return Vec::new();
    };
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: the data object OLE handed us; the medium is released below.
    let Ok(mut medium) = (unsafe { data.GetData(&format) }) else {
        return Vec::new();
    };
    // SAFETY: a CF_HDROP medium holds an HDROP in its global handle.
    let drop = HDROP(unsafe { medium.u.hGlobal }.0);
    // SAFETY: index u32::MAX asks for the number of files.
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    let found = (0..count)
        .filter_map(|index| {
            // SAFETY: asks for the length, then fills a buffer of that length and the final zero.
            let length = unsafe { DragQueryFileW(drop, index, None) };
            let mut name = vec![0u16; length as usize + 1];
            // SAFETY: as above.
            let written = unsafe { DragQueryFileW(drop, index, Some(&mut name)) };
            String::from_utf16(&name[..written as usize]).ok()
        })
        .collect();
    // SAFETY: the medium GetData filled, released once.
    unsafe { ReleaseStgMedium(&mut medium) };
    found
}

/// # Safety
/// `effect` is the pointer OLE passes to a drop target's method.
unsafe fn answer(effect: *mut DROPEFFECT, files: bool) {
    // SAFETY: valid for writes for the length of the call, as the caller says.
    if let Some(effect) = unsafe { effect.as_mut() } {
        *effect = if files { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let paths = paths(data.as_ref());
        self.files.set(!paths.is_empty());
        if self.files.get() {
            (self.tell)(DropNotice::Enter { paths });
        }
        // SAFETY: OLE's own pointer.
        unsafe { answer(effect, self.files.get()) };
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, _point: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: OLE's own pointer.
        unsafe { answer(effect, self.files.get()) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.files.replace(false) {
            (self.tell)(DropNotice::Leave);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let paths = paths(data.as_ref());
        self.files.set(false);
        // SAFETY: OLE's own pointer.
        unsafe { answer(effect, !paths.is_empty()) };
        if !paths.is_empty() {
            (self.tell)(DropNotice::Drop { paths });
        }
        Ok(())
    }
}
