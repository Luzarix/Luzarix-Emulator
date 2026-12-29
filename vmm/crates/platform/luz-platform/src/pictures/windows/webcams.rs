// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The webcams Media Foundation knows.

use windows::Win32::Media::MediaFoundation::{
    IMFActivate, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MFCreateAttributes,
    MFEnumDeviceSources,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{GUID, PWSTR};

use super::super::Webcam;
use crate::media::session::Session;

pub fn webcams() -> Result<Vec<Webcam>, String> {
    let session = Session::start()?;
    let found = list(&session).map_err(|e| e.message())?;
    Ok(found.into_iter().map(|(webcam, _)| webcam).collect())
}

/// Every webcam with what opens it.
pub fn list(_running: &Session) -> windows::core::Result<Vec<(Webcam, IMFActivate)>> {
    // SAFETY: the call fills `found` with `count` activation objects in memory of CoTaskMemAlloc; each is taken out of the
    // array (released when dropped) and the array freed after.
    let found: Vec<IMFActivate> = unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or_else(windows::core::Error::empty)?;
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let (mut found, mut count) = (std::ptr::null_mut(), 0);
        MFEnumDeviceSources(&attributes, &mut found, &mut count)?;
        let taken = (0..count as usize).filter_map(|at| (*found.add(at)).take());
        let taken = taken.collect();
        CoTaskMemFree(Some(found.cast_const().cast()));
        taken
    };
    let described = found.into_iter().filter_map(|activate| {
        let id = text(
            &activate,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
        )?;
        let name = text(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
        let name = name.unwrap_or_else(|| "Webcam".into());
        Some((Webcam { id, name }, activate))
    });
    Ok(described.collect())
}

fn text(activate: &IMFActivate, key: &GUID) -> Option<String> {
    let (mut text, mut length) = (PWSTR::null(), 0);
    // SAFETY: the call gives a NUL-terminated string of CoTaskMemAlloc, which is copied and freed.
    unsafe {
        activate
            .GetAllocatedString(key, &mut text, &mut length)
            .ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.as_ptr().cast_const().cast()));
        copy
    }
}
