// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Media Foundation samples in and out of an encoder: a frame into a sample, one `ProcessOutput` into bytes.

use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    IMFSample, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT, MFCreateDXGISurfaceBuffer,
    MFCreateMemoryBuffer, MFCreateSample, MFT_OUTPUT_DATA_BUFFER,
};
use windows::core::Interface;

use super::mft::error;
use super::units::Output;

/// A sample holding a copy of `data`, timed in 100 ns units.
pub(crate) fn sample(data: &[u8], time: i64, duration: i64) -> Result<IMFSample, String> {
    // SAFETY: a memory buffer of `data.len()` bytes is locked, filled with exactly that many and unlocked.
    unsafe {
        let buffer = MFCreateMemoryBuffer(data.len() as u32)
            .map_err(|e| error("MFCreateMemoryBuffer", e))?;
        let mut at: *mut u8 = std::ptr::null_mut();
        buffer
            .Lock(&mut at, None, None)
            .map_err(|e| error("Lock", e))?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len());
        buffer.Unlock().map_err(|e| error("Unlock", e))?;
        buffer
            .SetCurrentLength(data.len() as u32)
            .map_err(|e| error("SetCurrentLength", e))?;
        let sample = MFCreateSample().map_err(|e| error("MFCreateSample", e))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| error("AddBuffer", e))?;
        sample
            .SetSampleTime(time)
            .map_err(|e| error("SetSampleTime", e))?;
        sample
            .SetSampleDuration(duration)
            .map_err(|e| error("SetSampleDuration", e))?;
        Ok(sample)
    }
}

/// A sample of a Direct3D 11 texture (subresource 0), timed in 100 ns units.
pub(super) fn texture_sample(
    texture: &ID3D11Texture2D,
    time: i64,
    duration: i64,
) -> Result<IMFSample, String> {
    // SAFETY: a DXGI surface buffer referencing our texture, added to a new sample.
    unsafe {
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)
            .map_err(|e| error("MFCreateDXGISurfaceBuffer", e))?;
        let sample = MFCreateSample().map_err(|e| error("MFCreateSample", e))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| error("AddBuffer", e))?;
        sample
            .SetSampleTime(time)
            .map_err(|e| error("SetSampleTime", e))?;
        sample
            .SetSampleDuration(duration)
            .map_err(|e| error("SetSampleDuration", e))?;
        Ok(sample)
    }
}

fn bytes(sample: &IMFSample) -> Result<Vec<u8>, String> {
    // SAFETY: the contiguous buffer of an output sample is locked for reading and copied out.
    unsafe {
        let buffer = sample
            .ConvertToContiguousBuffer()
            .map_err(|e| error("ConvertToContiguousBuffer", e))?;
        let mut at: *mut u8 = std::ptr::null_mut();
        let mut length = 0u32;
        buffer
            .Lock(&mut at, None, Some(&mut length))
            .map_err(|e| error("Lock", e))?;
        let data = std::slice::from_raw_parts(at, length as usize).to_vec();
        buffer.Unlock().map_err(|e| error("Unlock", e))?;
        Ok(data)
    }
}

/// One `ProcessOutput` of stream 0: an access unit, or `None` when the encoder needs more input. `output_size` is
/// the buffer to give an encoder that does not provide its own samples (0 when it does).
pub(super) fn take_output(
    transform: &IMFTransform,
    output_size: u32,
) -> Result<Option<Output>, String> {
    let provided = if output_size == 0 {
        None
    } else {
        Some(sample(&vec![0; output_size as usize], 0, 0)?)
    };
    let mut output = [MFT_OUTPUT_DATA_BUFFER {
        dwStreamID: 0,
        pSample: std::mem::ManuallyDrop::new(provided),
        dwStatus: 0,
        pEvents: std::mem::ManuallyDrop::new(None),
    }];
    let mut status = 0u32;
    // SAFETY: one output buffer for stream 0; whatever sample and events the MFT leaves in it are taken back into
    // Rust ownership below and released when dropped.
    let result = unsafe { transform.ProcessOutput(0, &mut output, &mut status) };
    // SAFETY: each slot is taken exactly once and `output` is not used after.
    let sample = unsafe { std::mem::ManuallyDrop::take(&mut output[0].pSample) };
    // SAFETY: as above, for the events slot.
    drop(unsafe { std::mem::ManuallyDrop::take(&mut output[0].pEvents) });
    match result {
        Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
        Err(e) => Err(error("ProcessOutput", e)),
        Ok(()) => {
            let output = |sample: &IMFSample| {
                // SAFETY: a plain query of a sample we hold; it fails when the sample has no time.
                let time = unsafe { sample.GetSampleTime() }.ok();
                bytes(sample).map(|data| (time, data))
            };
            sample.as_ref().map(output).transpose()
        }
    }
}
