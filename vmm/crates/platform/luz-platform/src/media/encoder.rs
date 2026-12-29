// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Video encoding with Media Foundation: an encoder MFT fed NV12 frames, giving a [`Codec`]'s units (ADR 0048). A hardware
//! encoder (NVENC, AMF, Quick Sync; asynchronous), or for H.264 the software one. Low latency, constant bit rate, a key
//! frame on request and every `gop` frames. An encoder opened on a Direct3D 11 device takes NV12 textures of that device
//! (`encode_texture`, WU-A9-03) and no frame goes through the CPU.

use std::time::Duration;

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize,
    CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFDXGIDeviceManager,
    IMFMediaEventGenerator, IMFSample, IMFTransform, MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION,
    MFSTARTUP_LITE, MFStartup, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER,
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFVideoFormat_NV12, eAVEncCommonRateControlMode_CBR,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Interface;

use super::async_mft::AsyncPump;
use super::codec::Codec;
use super::mft::{
    Candidate, Mft, candidates, encoded_type, error, manager_of, variant_bool, variant_u32,
    video_type,
};
use super::samples::{sample, take_output, texture_sample};
use super::session::check;
use super::units::{Unit, Waiting};

/// What an encoder makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub codec: Codec,
    /// Even, like `height`.
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Bits per second.
    pub bitrate: u32,
    /// Frames from one key frame to the next.
    pub gop: u32,
}

/// Which encoder of the system is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which<'a> {
    /// The first hardware one that takes the settings; without one, and without a device, the software one of H.264.
    Any,
    /// The hardware one with this id (`encoders::find`).
    Hardware(&'a str),
    /// The one of the processor; H.264 only.
    Software,
}

pub struct Encoder {
    /// First: it is shut down before anything it uses is released.
    mft: Mft,
    codec: Option<ICodecAPI>,
    /// The event pump of an asynchronous (hardware) encoder.
    pump: Option<AsyncPump>,
    /// Output buffer to give a synchronous encoder that does not provide samples; 0 when it does.
    output_size: u32,
    frame_duration: i64,
    frames: i64,
    waiting: Waiting,
    /// The device manager of an encoder that takes textures; kept alive as long as the encoder.
    manager: Option<IMFDXGIDeviceManager>,
    /// For people.
    pub name: String,
    pub hardware: bool,
}

/// An encoder that takes frames now.
type Started = (Mft, Option<AsyncPump>, Option<ICodecAPI>);

/// Types, rate control and streaming start of an encoder; returns its CODECAPI.
fn configure(transform: &IMFTransform, settings: &Settings) -> Result<Option<ICodecAPI>, String> {
    // SAFETY: the transform is ours; the types are set output first, as encoders require.
    unsafe {
        transform
            .SetOutputType(0, &encoded_type(settings)?, 0)
            .map_err(|e| error("SetOutputType", e))?;
        transform
            .SetInputType(0, &video_type(&MFVideoFormat_NV12, settings)?, 0)
            .map_err(|e| error("SetInputType", e))?;
    }
    let codec = transform.cast::<ICodecAPI>().ok();
    if let Some(codec) = &codec {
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
            if settings.codec != Codec::H264 {
                // A frame that waits for a later one is late.
                let _ = codec.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &variant_u32(0));
            }
        }
    }
    // SAFETY: the start messages of our transform, its types set.
    unsafe {
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            .map_err(|e| error("begin", e))?;
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
            .map_err(|e| error("start", e))?;
    }
    Ok(codec)
}

/// Starts a hardware encoder, unlocked for asynchronous use; given `manager`, it takes textures.
fn start_hardware(
    candidate: &Candidate,
    settings: &Settings,
    manager: Option<&IMFDXGIDeviceManager>,
) -> Result<Started, String> {
    let mft = candidate.open()?;
    let transform = &mft.transform;
    // SAFETY: an asynchronous MFT is unlocked through its own attributes before any other call; the device
    // manager is handed over before the media types.
    unsafe {
        let attributes = transform
            .GetAttributes()
            .map_err(|e| error("GetAttributes", e))?;
        attributes
            .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
            .map_err(|e| error("unlock", e))?;
        if let Some(manager) = manager {
            transform
                .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)
                .map_err(|e| error("Direct3D manager", e))?;
        }
    }
    let events = transform
        .cast::<IMFMediaEventGenerator>()
        .map_err(|e| error("events", e))?;
    let codec = configure(transform, settings)?;
    Ok((mft, Some(AsyncPump::new(events)), codec))
}

/// The first of the system's encoders that starts, with its name.
fn start(
    settings: &Settings,
    which: Which,
    manager: Option<&IMFDXGIDeviceManager>,
) -> Result<(Started, String, bool), String> {
    let codec = settings.codec;
    let mut refused = format!("no hardware {} encoder", codec.name());
    if which != Which::Software {
        for candidate in candidates(&codec.format().0, true)? {
            if matches!(which, Which::Hardware(id) if id != candidate.id) {
                continue;
            }
            match start_hardware(&candidate, settings, manager) {
                Ok(started) => return Ok((started, candidate.name, true)),
                Err(error) => refused = format!("{}: {error}", candidate.name),
            }
        }
    }
    if codec != Codec::H264 || manager.is_some() || matches!(which, Which::Hardware(_)) {
        return Err(refused);
    }
    let software = candidates(&codec.format().0, false)?.into_iter().next();
    let software = software.ok_or("no H.264 encoder (Media Foundation missing?)")?;
    let mft = software.open()?;
    let api = configure(&mft.transform, settings)?;
    Ok(((mft, None, api), software.name, false))
}

/// Starts COM and Media Foundation for the encoders of this thread.
pub(super) fn begin() -> Result<(), String> {
    check()?;
    // SAFETY: COM and Media Foundation start once per thread / process; repeated calls are counted.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|e| error("MFStartup", e))
    }
}

impl Encoder {
    /// Opens an encoder; with `device` (from `nv12::video_device`) a hardware one that takes NV12 textures of it.
    pub fn open(
        settings: &Settings,
        which: Which,
        device: Option<&ID3D11Device>,
    ) -> Result<Encoder, String> {
        begin()?;
        let manager = device.map(manager_of).transpose()?;
        let ((mft, pump, codec), name, hardware) = start(settings, which, manager.as_ref())?;
        // SAFETY: stream info of our configured transform.
        let stream = unsafe { mft.transform.GetOutputStreamInfo(0) }
            .map_err(|e| error("GetOutputStreamInfo", e))?;
        let provides = stream.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
        Ok(Encoder {
            mft,
            codec,
            pump,
            output_size: if provides {
                0
            } else {
                stream.cbSize.max(settings.width * settings.height)
            },
            frame_duration: (Duration::from_secs(1).as_nanos() / 100) as i64
                / i64::from(settings.fps.max(1)),
            frames: 0,
            waiting: Waiting::default(),
            manager,
            name,
            hardware,
        })
    }

    /// Encodes one NV12 frame (`width * height * 3 / 2` bytes) shown at `time_us`, on the caller's clock; returns the
    /// units ready so far. A hardware encoder gives a frame's unit a little later: [`Encoder::ready`].
    pub fn encode(
        &mut self,
        nv12: &[u8],
        time_us: u64,
        key_frame: bool,
    ) -> Result<Vec<Unit>, String> {
        let duration = self.frame_duration;
        self.submit(time_us, key_frame, |time| sample(nv12, time, duration))
    }

    /// Encodes one NV12 texture of the encoder's device; the texture must stay unchanged until the encoder has
    /// taken it (a pool of textures in turn, `nv12::Nv12Converter`).
    pub fn encode_texture(
        &mut self,
        texture: &ID3D11Texture2D,
        time_us: u64,
        key_frame: bool,
    ) -> Result<Vec<Unit>, String> {
        if self.manager.is_none() {
            return Err("the encoder has no Direct3D device".into());
        }
        let duration = self.frame_duration;
        self.submit(time_us, key_frame, |time| {
            texture_sample(texture, time, duration)
        })
    }

    /// Whether a frame has no unit yet.
    pub fn busy(&self) -> bool {
        self.waiting.any()
    }

    /// The units that became ready since the last call, without waiting.
    pub fn ready(&mut self) -> Result<Vec<Unit>, String> {
        let mut outputs = Vec::new();
        if let Some(pump) = &mut self.pump {
            pump.collect(&self.mft.transform, &mut outputs)?;
        }
        Ok(self.waiting.units(outputs))
    }

    fn submit(
        &mut self,
        time_us: u64,
        key_frame: bool,
        frame: impl FnOnce(i64) -> Result<IMFSample, String>,
    ) -> Result<Vec<Unit>, String> {
        let mut outputs = Vec::new();
        if let Some(pump) = &mut self.pump {
            pump.wait_for_input(&self.mft.transform, &mut outputs)?;
        }
        if key_frame && let Some(codec) = &self.codec {
            // SAFETY: a CODECAPI property of our encoder.
            let _ = unsafe { codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &variant_u32(1)) };
        }
        let time = self.frames * self.frame_duration;
        let input = frame(time)?;
        self.frames += 1;
        self.waiting.given(time, time_us);
        // SAFETY: the sample is ours and stays alive for the call.
        unsafe { self.mft.transform.ProcessInput(0, &input, 0) }
            .map_err(|e| error("ProcessInput", e))?;
        match &mut self.pump {
            Some(pump) => pump.collect(&self.mft.transform, &mut outputs)?,
            None => {
                while let Some(output) = take_output(&self.mft.transform, self.output_size)? {
                    outputs.push(output);
                }
            }
        }
        Ok(self.waiting.units(outputs))
    }
}
