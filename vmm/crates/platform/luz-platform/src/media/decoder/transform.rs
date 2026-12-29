// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Setting up a decoder of Media Foundation: finding it, tying it to the graphics card, its media types.

use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVLowLatencyMode, IMFActivate, IMFDXGIDeviceManager, IMFMediaType, IMFTransform,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SA_D3D11_AWARE,
    MFCreateDXGIDeviceManager, MFCreateMediaType, MFMediaType_Video, MFT_CATEGORY_VIDEO_DECODER,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_REGISTER_TYPE_INFO,
    MFTEnumEx, MFVideoFormat_AV1, MFVideoFormat_H264, MFVideoFormat_HEVC, MFVideoFormat_NV12,
    MFVideoFormat_VP90, MFVideoInterlace_MixedInterlaceOrProgressive,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{GUID, Interface};

use super::Codec;
use crate::media::mft::error;

fn subtype(codec: Codec) -> GUID {
    match codec {
        Codec::Avc => MFVideoFormat_H264,
        Codec::Hevc => MFVideoFormat_HEVC,
        Codec::Vp9 => MFVideoFormat_VP90,
        Codec::Av1 => MFVideoFormat_AV1,
    }
}

/// Windows' decoders of `codec`, the preferred one first. HEVC, VP9 and AV1 are extensions of the Microsoft Store.
pub(super) fn found(codec: Codec) -> Result<Vec<IMFActivate>, String> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype(codec),
    };
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: MFTEnumEx fills `list` with `count` activation objects it allocated with CoTaskMemAlloc; each is taken
    // out of the array (ownership moves to Rust, released when dropped) and the array freed after.
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_DECODER,
            MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            None,
            &mut list,
            &mut count,
        )
        .map_err(|e| error("video decoders of Windows", e))?;
        let activations = (0..count as usize)
            .filter_map(|at| (*list.add(at)).take())
            .collect();
        CoTaskMemFree(Some(list as *const _));
        Ok(activations)
    }
}

/// The decoder of `codec` working on `device`, ready for access units.
pub(super) fn open(
    codec: Codec,
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<IMFTransform, String> {
    let mut why = format!("Windows has no {} decoder", codec.name());
    for activation in found(codec)? {
        // SAFETY: activates an object of ours; it is released when dropped.
        let made = unsafe { activation.ActivateObject::<IMFTransform>() };
        let ready = made.map_err(|e| error("decoder", e)).and_then(|transform| {
            set_up(&transform, codec, device, width, height).map(|()| transform)
        });
        match ready {
            Ok(transform) => return Ok(transform),
            Err(reason) => why = format!("{} decoder: {reason}", codec.name()),
        }
    }
    Err(why)
}

fn set_up(
    transform: &IMFTransform,
    codec: Codec,
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<(), String> {
    // SAFETY: plain COM calls on interfaces we hold; the decoder takes its own reference of the device manager, whose
    // address is the message's argument.
    unsafe {
        let attributes = transform
            .GetAttributes()
            .map_err(|e| error("attributes", e))?;
        if attributes.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) == 0 {
            return Err("it does not use the graphics card".into());
        }
        // A picture leaves as soon as the stream's own order allows it, not when a queue is full.
        let _ = attributes.SetUINT32(&CODECAPI_AVLowLatencyMode, 1);
        let manager = device_manager(device)?;
        transform
            .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)
            .map_err(|e| error("graphics card", e))?;
        transform
            .SetInputType(0, &input_type(codec, width, height)?, 0)
            .map_err(|e| error("input type", e))?;
        choose_output(transform)?;
        for message in [
            MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
            MFT_MESSAGE_NOTIFY_START_OF_STREAM,
        ] {
            transform
                .ProcessMessage(message, 0)
                .map_err(|e| error("start", e))?;
        }
    }
    Ok(())
}

fn device_manager(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager, String> {
    let (mut token, mut manager) = (0u32, None);
    // SAFETY: the out-parameters are locals; the manager keeps its own reference of the device.
    unsafe {
        MFCreateDXGIDeviceManager(&mut token, &mut manager)
            .map_err(|e| error("device manager", e))?;
        let manager = manager.ok_or("device manager: none")?;
        manager
            .ResetDevice(device, token)
            .map_err(|e| error("device manager", e))?;
        Ok(manager)
    }
}

fn input_type(codec: Codec, width: u32, height: u32) -> Result<IMFMediaType, String> {
    // SAFETY: plain attribute setters on a media type of ours.
    let made = unsafe {
        MFCreateMediaType().and_then(|kind| {
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &subtype(codec))?;
            let mode = MFVideoInterlace_MixedInterlaceOrProgressive.0 as u32;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, mode)?;
            let size = (u64::from(width) << 32) | u64::from(height);
            kind.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            Ok(kind)
        })
    };
    made.map_err(|e| error("input type", e))
}

/// Chooses NV12 among what the decoder offers for its stream now; ten-bit streams offer none.
pub(super) fn choose_output(transform: &IMFTransform) -> Result<IMFMediaType, String> {
    // SAFETY: getters and one setter on our transform; the list of types ends with an error.
    unsafe {
        let mut offered = (0..).map_while(|at| transform.GetOutputAvailableType(0, at).ok());
        let kind = offered
            .find(|kind| {
                kind.GetGUID(&MF_MT_SUBTYPE)
                    .is_ok_and(|found| found == MFVideoFormat_NV12)
            })
            .ok_or("the stream has no eight-bit 4:2:0 pictures")?;
        transform
            .SetOutputType(0, &kind, 0)
            .map_err(|e| error("output type", e))?;
        Ok(kind)
    }
}
