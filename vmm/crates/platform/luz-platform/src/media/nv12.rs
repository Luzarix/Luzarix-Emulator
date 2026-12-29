// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! RGBA → NV12 on the GPU (stage A9, WU-A9-03): a Direct3D 11 video processor converts a frame ring's shared texture
//! into one of a few NV12 textures the hardware encoder reads directly; no pixel goes through the CPU.

use std::collections::HashMap;

use windows::Win32::Foundation::{HMODULE, LUID, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, D3D11CreateDevice, ID3D11Device, ID3D11Multithread,
    ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice, ID3D11VideoProcessor,
    ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::core::Interface;

use super::mft::error;

/// `D3D11_VIDEO_PROCESSOR_NOMINAL_RANGE_16_235` in the `Nominal_Range` bits; BT.601 matrix (bit 2 clear).
const STUDIO: u32 = 1 << 4;

/// A Direct3D 11 device on the adapter `luid` that video processing and Media Foundation encoders can share
/// (video support, multithread protection).
pub fn video_device(luid: u64) -> Result<ID3D11Device, String> {
    // SAFETY: plain COM calls; out-parameters are locals that outlive the calls.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory1().map_err(|e| error("DXGI", e))?;
        let adapter: IDXGIAdapter = factory
            .EnumAdapterByLuid(LUID {
                LowPart: luid as u32,
                HighPart: (luid >> 32) as i32,
            })
            .map_err(|e| error("adapter", e))?;
        let mut device = None;
        D3D11CreateDevice(
            &adapter,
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
        let multithread: ID3D11Multithread = device.cast().map_err(|e| error("multithread", e))?;
        let _ = multithread.SetMultithreadProtected(true);
        Ok(device)
    }
}

/// Converts RGBA textures of one size into a round of NV12 textures.
pub struct Nv12Converter {
    device: ID3D11Device,
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    outputs: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    /// Input views by the texture's address: the ring's textures are few and live as long as the converter.
    inputs: HashMap<usize, ID3D11VideoProcessorInputView>,
    next: usize,
    width: u32,
    height: u32,
}

impl Nv12Converter {
    /// A converter for `width`×`height` frames on `device` (from [`video_device`]) with `pool` NV12 textures: the
    /// encoder may still read one while the next is written.
    pub fn new(
        device: &ID3D11Device,
        width: u32,
        height: u32,
        pool: usize,
    ) -> Result<Nv12Converter, String> {
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: width,
            InputHeight: height,
            OutputFrameRate: rate,
            OutputWidth: width,
            OutputHeight: height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        // SAFETY: COM calls on interfaces of our device; descriptors are locals.
        unsafe {
            let video: ID3D11VideoDevice = device.cast().map_err(|e| error("video device", e))?;
            let context: ID3D11VideoContext = device
                .GetImmediateContext()
                .map_err(|e| error("context", e))?
                .cast()
                .map_err(|e| error("video context", e))?;
            let enumerator = video
                .CreateVideoProcessorEnumerator(&content)
                .map_err(|e| error("processor enumerator", e))?;
            let processor = video
                .CreateVideoProcessor(&enumerator, 0)
                .map_err(|e| error("video processor", e))?;
            let outputs = output_textures(device, &video, &enumerator, width, height, pool)?;
            set_up(&context, &processor, width, height);
            Ok(Nv12Converter {
                device: device.clone(),
                video,
                context,
                enumerator,
                processor,
                outputs,
                inputs: HashMap::new(),
                next: 0,
                width,
                height,
            })
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    /// Queues the conversion of `input` (an RGBA texture of this device, after its fence wait) and returns the NV12
    /// texture it goes into.
    pub fn convert(&mut self, input: &ID3D11Texture2D) -> Result<ID3D11Texture2D, String> {
        let key = input.as_raw() as usize;
        if !self.inputs.contains_key(&key) {
            let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            let mut view = None;
            // SAFETY: an input view of a texture of our device, for our enumerator.
            unsafe {
                self.video.CreateVideoProcessorInputView(
                    input,
                    &self.enumerator,
                    &desc,
                    Some(&mut view),
                )
            }
            .map_err(|e| error("input view", e))?;
            self.inputs.insert(key, view.ok_or("input view: none")?);
        }
        let (texture, output) = &self.outputs[self.next];
        self.next = (self.next + 1) % self.outputs.len();
        let streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: std::mem::ManuallyDrop::new(self.inputs.get(&key).cloned()),
            ..Default::default()
        }];
        // SAFETY: one stream of our processor into one of our output views; the stream holds one reference of
        // the input view, released right after.
        let result = unsafe {
            self.context
                .VideoProcessorBlt(&self.processor, output, 0, &streams)
        };
        let [stream] = streams;
        drop(std::mem::ManuallyDrop::into_inner(stream.pInputSurface));
        result.map_err(|e| error("VideoProcessorBlt", e))?;
        Ok(texture.clone())
    }
}

/// `pool` NV12 textures the processor writes and the encoder reads, with their output views.
///
/// # Safety
/// `video` and `enumerator` belong to `device`.
unsafe fn output_textures(
    device: &ID3D11Device,
    video: &ID3D11VideoDevice,
    enumerator: &ID3D11VideoProcessorEnumerator,
    width: u32,
    height: u32,
    pool: usize,
) -> Result<Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>, String> {
    // SAFETY: COM calls of the caller's device; descriptors are locals.
    unsafe {
        let mut outputs = Vec::with_capacity(pool);
        for _ in 0..pool.max(1) {
            let texture = nv12_texture(device, width, height)?;
            let view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            let mut view = None;
            video
                .CreateVideoProcessorOutputView(&texture, enumerator, &view_desc, Some(&mut view))
                .map_err(|e| error("output view", e))?;
            outputs.push((texture, view.ok_or("output view: none")?));
        }
        Ok(outputs)
    }
}

/// A texture video processing writes and encoders read.
pub(super) fn nv12_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<ID3D11Texture2D, String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: a COM call on the caller's device; the descriptor and the result are locals.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| error("NV12 texture", e))?;
    texture.ok_or_else(|| "NV12 texture: none".into())
}

/// Whole-frame rectangles and colour spaces of `processor`'s stream 0 and output.
///
/// # Safety
/// `processor` belongs to the device of `context`.
unsafe fn set_up(
    context: &ID3D11VideoContext,
    processor: &ID3D11VideoProcessor,
    width: u32,
    height: u32,
) {
    // SAFETY: plain state calls on the caller's processor.
    unsafe {
        let all = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        context.VideoProcessorSetStreamSourceRect(processor, 0, true, Some(&all));
        context.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&all));
        context.VideoProcessorSetOutputTargetRect(processor, true, Some(&all));
        // The ring's RGBA is full range; the encoder's NV12 is BT.601 studio range (16-235), as decoders expect
        // of an H.264 stream without range signalling. Bit fields: RGB_Range bit 1, Nominal_Range bits 4-5.
        context.VideoProcessorSetStreamColorSpace(
            processor,
            0,
            &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 },
        );
        context.VideoProcessorSetOutputColorSpace(
            processor,
            &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: STUDIO },
        );
    }
}
