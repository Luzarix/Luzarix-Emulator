// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The shader on WARP (software Direct3D): drawn off screen and read back.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_USAGE_STAGING, D3D11CreateDevice,
};

use super::*;
use crate::screen::mapping::Geometry;

fn warp() -> (ID3D11Device, ID3D11DeviceContext) {
    let (mut device, mut context) = (None, None);
    // SAFETY: valid out-parameters; the software driver needs no adapter.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .expect("a WARP device");
    }
    (device.expect("device"), context.expect("context"))
}

fn texture(device: &ID3D11Device, (width, height): (u32, u32), staging: bool) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: if staging { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
        BindFlags: if staging { 0 } else { D3D11_BIND_RENDER_TARGET.0 as u32 },
        CPUAccessFlags: if staging { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: a full description and a valid out-parameter.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)).expect("a texture") };
    texture.expect("texture")
}

fn read(context: &ID3D11DeviceContext, staging: &ID3D11Texture2D, (width, height): (u32, u32)) -> Vec<u32> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: a staging texture of `width` × `height` 4-byte pixels, mapped for reading and unmapped here.
    unsafe {
        context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).expect("mapped");
        let mut pixels = Vec::new();
        for row in 0..height {
            let start = (mapped.pData as *const u8).add((row * mapped.RowPitch) as usize) as *const u32;
            pixels.extend_from_slice(std::slice::from_raw_parts(start, width as usize));
        }
        context.Unmap(staging, 0);
        pixels
    }
}

/// A 4 × 2 frame whose pixels are their own index, drawn for every turn: each output pixel is the panel pixel that
/// a touch at the same place goes to (`mapping::Geometry`).
#[test]
fn every_turn_shows_the_pixel_that_a_touch_would_hit() {
    let (device, context) = warp();
    let mut turner = Turner::new(&device).expect("the shaders compile");
    let frame: Vec<u32> = (0..8).map(|index| 0xff00_0000 | index).collect();
    let source = turner.source(&device, 4, 2).expect("a source");
    // SAFETY: 4 × 2 pixels of 4 bytes, rows of 16.
    unsafe { context.UpdateSubresource(&source, 0, None, frame.as_ptr() as *const c_void, 16, 0) };
    for (turns, expected) in [(1, [3, 7, 2, 6, 1, 5, 0, 4]), (2, [7, 6, 5, 4, 3, 2, 1, 0]), (3, [4, 0, 5, 1, 6, 2, 7, 3])]
    {
        let size = upright(4, 2, turns);
        let (target, staging) = (texture(&device, size, false), texture(&device, size, true));
        turner.draw(&device, &context, &target, turns).expect("drawn");
        // SAFETY: two textures of one size and format on this device.
        unsafe { context.CopyResource(&staging, &target) };
        let drawn: Vec<u32> = read(&context, &staging, size).iter().map(|pixel| pixel & 0xff).collect();
        assert_eq!(drawn, expected, "turns {turns}");
        let geometry =
            Geometry { device_width: 4, device_height: 2, view_width: size.0, view_height: size.1, turns };
        let touched: Vec<u32> = (0..size.1)
            .flat_map(|y| (0..size.0).map(move |x| (x, y)))
            .map(|(x, y)| geometry.to_device(x as i32, y as i32))
            .map(|(x, y)| (y * 4 + x) as u32)
            .collect();
        assert_eq!(drawn, touched, "turns {turns}");
    }
}
