// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Setting up a Media Foundation encoder: the MFTs of the system, their life, media types, CODECAPI values.

use std::mem::ManuallyDrop;
use std::thread;
use std::time::Duration;

use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize, CODECAPI_AVLowLatencyMode,
    ICodecAPI, IMFActivate, IMFDXGIDeviceManager, IMFMediaType, IMFShutdown, IMFTransform,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG2_PROFILE, MF_MT_SUBTYPE, MFCreateDXGIDeviceManager, MFCreateMediaType,
    MFMediaType_Video, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT, MFT_ENUM_HARDWARE_URL_Attribute,
    MFT_FRIENDLY_NAME_Attribute, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_END_STREAMING,
    MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
    eAVEncCommonRateControlMode_CBR,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_UI4};
use windows::core::{GUID, Interface};

use super::codec::Codec;
use super::encoder::Settings;
use super::{av1, h264, hevc};

pub(super) fn error(context: &str, e: windows::core::Error) -> String {
    format!("{context}: {e}")
}

pub(super) fn variant_u32(value: u32) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: a zeroed VARIANT gets a type tag and the matching union member; nothing is read before.
    unsafe {
        (*v.Anonymous.Anonymous).vt = VT_UI4;
        (*v.Anonymous.Anonymous).Anonymous.ulVal = value;
    }
    v
}

fn variant_bool(value: bool) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: as in `variant_u32`; VARIANT_TRUE is -1.
    unsafe {
        (*v.Anonymous.Anonymous).vt = VT_BOOL;
        (*v.Anonymous.Anonymous).Anonymous.boolVal =
            windows::Win32::Foundation::VARIANT_BOOL(if value { -1 } else { 0 });
    }
    v
}

/// How long a closed encoder's last reference is kept; what its driver still has to do takes milliseconds.
const KEPT_AFTER_CLOSE: Duration = Duration::from_secs(2);

/// An encoder MFT. Dropped, it is shut down at once and released later: NVIDIA's encoder (driver 610.88) leaves work of its
/// own queued that uses the object without holding it, and a release right after the last frame ended the process
/// (an access violation in 4 of 10 runs on a busy host, still 1 in 10 with the encoder drained and shut down first).
pub(super) struct Mft {
    pub(super) transform: IMFTransform,
    activation: IMFActivate,
}

/// A reference that is only released, on another thread.
struct Kept(#[expect(dead_code, reason = "held, never used")] IMFTransform);

// SAFETY: encoder MFTs live in the multithreaded apartment (`Encoder::open`), where any thread may release them.
unsafe impl Send for Kept {}

impl Drop for Mft {
    fn drop(&mut self) {
        // SAFETY: the last calls to our own transform. Every one may be refused (an encoder that never started, a
        // synchronous one without IMFShutdown); there is nothing left to do then.
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(encoder) = self.transform.cast::<IMFShutdown>() {
                let _ = encoder.Shutdown();
            }
            let _ = self.activation.ShutdownObject();
        }
        let kept = ManuallyDrop::new(Kept(self.transform.clone()));
        // Without a thread the reference is never released: a little memory instead of a crash.
        let _ = thread::Builder::new()
            .name("encoder-release".into())
            .spawn(move || {
                thread::sleep(KEPT_AFTER_CLOSE);
                drop(ManuallyDrop::into_inner(kept));
            });
    }
}

/// An encoder of this system that takes NV12, not opened yet.
pub(super) struct Candidate {
    activation: IMFActivate,
    /// For people.
    pub(super) name: String,
    /// The same one in every process: an adapter's encoder has an address of its own, others their name.
    pub(super) id: String,
}

impl Candidate {
    pub(super) fn open(&self) -> Result<Mft, String> {
        // SAFETY: an activation object of the list; what it makes is ours.
        let transform = unsafe { self.activation.ActivateObject::<IMFTransform>() }
            .map_err(|e| error("ActivateObject", e))?;
        Ok(Mft {
            transform,
            activation: self.activation.clone(),
        })
    }
}

/// A text of an activation object; empty when it has none.
fn text(activation: &IMFActivate, key: &GUID) -> String {
    let mut text = [0u16; 512];
    let mut length = 0u32;
    // SAFETY: the buffer and the length are locals that outlive the call.
    let read = unsafe { activation.GetString(key, &mut text, Some(&mut length)) };
    match read {
        Ok(()) => String::from_utf16_lossy(&text[..length as usize]),
        Err(_) => String::new(),
    }
}

/// The system's encoders of NV12 into `format`, its best first: the asynchronous ones of the graphics cards, or the
/// synchronous ones of the processor.
pub(super) fn candidates(format: &GUID, hardware: bool) -> Result<Vec<Candidate>, String> {
    let [input, output] = [MFVideoFormat_NV12, *format].map(|subtype| MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype,
    });
    let kind = if hardware {
        MFT_ENUM_FLAG_HARDWARE
    } else {
        MFT_ENUM_FLAG_SYNCMFT
    };
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: MFTEnumEx fills `list` with `count` activation objects it allocated with CoTaskMemAlloc; each is
    // taken out of the array (ownership moves to Rust, released when dropped) and the array freed after.
    let activations: Vec<Option<IMFActivate>> = unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            kind | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        )
        .map_err(|e| error("MFTEnumEx", e))?;
        let taken = (0..count as usize).map(|i| (*list.add(i)).take()).collect();
        CoTaskMemFree(Some(list as *const _));
        taken
    };
    let known = activations.into_iter().flatten().map(|activation| {
        let name = text(&activation, &MFT_FRIENDLY_NAME_Attribute);
        let address = text(&activation, &MFT_ENUM_HARDWARE_URL_Attribute);
        Candidate {
            id: if address.is_empty() {
                name.clone()
            } else {
                address
            },
            activation,
            name,
        }
    });
    Ok(known.collect())
}

/// Moving pictures of `settings`' size and rate in `format`.
pub(crate) fn video_type(format: &GUID, settings: &Settings) -> Result<IMFMediaType, String> {
    // SAFETY: plain attribute setters on a media type this function owns.
    unsafe {
        let t = MFCreateMediaType().map_err(|e| error("MFCreateMediaType", e))?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| error("major type", e))?;
        t.SetGUID(&MF_MT_SUBTYPE, format)
            .map_err(|e| error("subtype", e))?;
        let size = (u64::from(settings.width) << 32) | u64::from(settings.height);
        t.SetUINT64(&MF_MT_FRAME_SIZE, size)
            .map_err(|e| error("frame size", e))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(settings.fps) << 32) | 1)
            .map_err(|e| error("frame rate", e))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| error("interlace", e))?;
        Ok(t)
    }
}

/// What an encoder of `settings.codec` gives: [`video_type`] with its bit rate and profile.
pub(crate) fn encoded_type(settings: &Settings) -> Result<IMFMediaType, String> {
    let (format, profile) = settings.codec.format();
    let t = video_type(&format, settings)?;
    // SAFETY: as in `video_type`.
    unsafe {
        t.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate)
            .map_err(|e| error("bit rate", e))?;
        t.SetUINT32(&MF_MT_MPEG2_PROFILE, profile)
            .map_err(|e| error("profile", e))?;
    }
    Ok(t)
}

/// Low latency, constant bit rate, the distance of key frames, no B pictures.
pub(super) fn set_properties(codec: &ICodecAPI, settings: &Settings, hardware: bool) {
    let cbr = eAVEncCommonRateControlMode_CBR.0 as u32;
    // SAFETY: CODECAPI properties of the encoder, set before streaming; an encoder may refuse some.
    unsafe {
        let _ = codec.SetValue(&CODECAPI_AVLowLatencyMode, &variant_bool(true));
        let _ = codec.SetValue(&CODECAPI_AVEncCommonRateControlMode, &variant_u32(cbr));
        let _ = codec.SetValue(
            &CODECAPI_AVEncCommonMeanBitRate,
            &variant_u32(settings.bitrate),
        );
        let _ = codec.SetValue(&CODECAPI_AVEncMPVGOPSize, &variant_u32(settings.gop));
        if !hardware || settings.codec != Codec::H264 {
            // A frame that waits for a later one is late.
            let _ = codec.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &variant_u32(0));
        }
    }
}

impl Codec {
    /// Its name in Media Foundation, and the profile streams use.
    pub(super) fn format(self) -> (GUID, u32) {
        match self {
            Codec::H264 => (h264::settings::FORMAT, h264::settings::PROFILE),
            Codec::Hevc => (hevc::settings::FORMAT, hevc::settings::PROFILE),
            Codec::Av1 => (av1::settings::FORMAT, av1::settings::PROFILE),
        }
    }
}

/// A device manager for `device`.
pub(super) fn manager_of(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager, String> {
    let (mut token, mut manager) = (0u32, None);
    // SAFETY: a device manager created and pointed at our device.
    unsafe {
        MFCreateDXGIDeviceManager(&mut token, &mut manager)
            .map_err(|e| error("MFCreateDXGIDeviceManager", e))?;
        let manager: IMFDXGIDeviceManager = manager.ok_or("device manager: none")?;
        manager
            .ResetDevice(device, token)
            .map_err(|e| error("ResetDevice", e))?;
        Ok(manager)
    }
}
