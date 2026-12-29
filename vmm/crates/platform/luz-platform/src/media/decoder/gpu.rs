// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The Direct3D 11 device that decodes, and what it can decode.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0, D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
    D3D11_DECODER_PROFILE_HEVC_VLD_MAIN, D3D11_DECODER_PROFILE_VP9_VLD_PROFILE0, D3D11_SDK_VERSION,
    D3D11CreateDevice, ID3D11Device, ID3D11Multithread, ID3D11VideoDevice,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    IDXGIAdapter1, IDXGIFactory6,
};
use windows::core::{GUID, Interface};

use super::Codec;
use crate::media::mft::error;

/// A computer has a few adapters; the list ends with an error long before.
const MOST_ADAPTERS: u32 = 16;

fn profile(codec: Codec) -> GUID {
    match codec {
        Codec::Avc => D3D11_DECODER_PROFILE_H264_VLD_NOFGT,
        Codec::Hevc => D3D11_DECODER_PROFILE_HEVC_VLD_MAIN,
        Codec::Vp9 => D3D11_DECODER_PROFILE_VP9_VLD_PROFILE0,
        Codec::Av1 => D3D11_DECODER_PROFILE_AV1_VLD_PROFILE0,
    }
}

/// A device on `adapter` that decoders of Media Foundation may use from threads of their own.
fn device_on(adapter: &IDXGIAdapter1) -> Result<ID3D11Device, String> {
    let mut device = None;
    // SAFETY: plain COM calls; the out-parameter is a local that outlives the call.
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .map_err(|e| error("Direct3D 11 with video", e))?;
        let device: ID3D11Device = device.ok_or("Direct3D 11: no device")?;
        let threads: ID3D11Multithread = device.cast().map_err(|e| error("multithread", e))?;
        let _ = threads.SetMultithreadProtected(true);
        Ok(device)
    }
}

/// The formats `device` decodes into NV12.
fn codecs_of(device: &ID3D11Device) -> Vec<Codec> {
    let Ok(video) = device.cast::<ID3D11VideoDevice>() else {
        return Vec::new();
    };
    // SAFETY: queries on a live device; the profile is a local that outlives the call.
    let decodes = |codec: &Codec| unsafe {
        video
            .CheckVideoDecoderFormat(&profile(*codec), DXGI_FORMAT_NV12)
            .is_ok_and(|supported| supported.as_bool())
    };
    Codec::ALL.into_iter().filter(decodes).collect()
}

/// The first graphics card that decodes, the strongest before the others as for the device's own graphics, and what it
/// decodes. `None`: no card does.
pub(super) fn decoding_device() -> Result<Option<(ID3D11Device, Vec<Codec>)>, String> {
    // SAFETY: creates a factory; the calls below return adapters or an error at the end of the list.
    let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory1() }.map_err(|e| error("DXGI", e))?;
    let adapters = (0..MOST_ADAPTERS).map_while(|at| {
        // SAFETY: as above.
        unsafe { factory.EnumAdapterByGpuPreference(at, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) }.ok()
    });
    for adapter in adapters {
        let adapter: IDXGIAdapter1 = adapter;
        // SAFETY: a live adapter; the description is returned by value.
        let software = unsafe { adapter.GetDesc1() }
            .is_ok_and(|desc| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0.cast_unsigned() != 0);
        let Ok(device) = device_on(&adapter) else {
            continue;
        };
        let codecs = codecs_of(&device);
        if !software && !codecs.is_empty() {
            return Ok(Some((device, codecs)));
        }
    }
    Ok(None)
}
