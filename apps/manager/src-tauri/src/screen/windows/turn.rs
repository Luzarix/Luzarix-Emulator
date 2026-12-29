// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The turned picture (ADR 0035): the panel never turns, so a frame of a turned device is drawn upright here. The
//! frame goes into a texture of its own and one full-screen triangle reads it with turned coordinates, pixel for
//! pixel. The shader is compiled on first use (`d3dcompiler_47.dll` of Windows); an upright picture needs none.

use std::ffi::c_void;

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Device,
    ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D,
    ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::{Error, PCSTR, Result, s};

/// The panel pixel behind an output pixel, per `turns` (the table of `docs/lvmp.md`).
const SHADER: &str = "
Texture2D<float4> frame : register(t0);
float4 corner(uint id : SV_VertexID) : SV_Position {
    return float4(id == 1 ? 3.0 : -1.0, id == 2 ? -3.0 : 1.0, 0.0, 1.0);
}
int2 last() { uint w, h; frame.GetDimensions(w, h); return int2(w, h) - 1; }
float4 turn1(float4 at : SV_Position) : SV_Target {
    int2 p = int2(at.xy);
    return frame.Load(int3(last().x - p.y, p.x, 0));
}
float4 turn2(float4 at : SV_Position) : SV_Target {
    return frame.Load(int3(last() - int2(at.xy), 0));
}
float4 turn3(float4 at : SV_Position) : SV_Target {
    int2 p = int2(at.xy);
    return frame.Load(int3(p.y, last().y - p.x, 0));
}
";

/// The size of the upright picture of a `width` × `height` panel.
pub fn upright(width: u32, height: u32, turns: u8) -> (u32, u32) {
    if turns.is_multiple_of(2) { (width, height) } else { (height, width) }
}

struct Source {
    size: (u32, u32),
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

pub struct Turner {
    vertices: ID3D11VertexShader,
    pixels: [ID3D11PixelShader; 3],
    source: Option<Source>,
}

impl Turner {
    pub fn new(device: &ID3D11Device) -> Result<Turner> {
        let vertex_code = compile(s!("corner"), s!("vs_4_0"))?;
        let mut vertices = None;
        // SAFETY: the byte code of the blob, which lives through the call; a valid out-parameter.
        unsafe { device.CreateVertexShader(bytes(&vertex_code), None, Some(&mut vertices))? };
        let pixel = |entry: PCSTR| -> Result<ID3D11PixelShader> {
            let code = compile(entry, s!("ps_4_0"))?;
            let mut shader = None;
            // SAFETY: as above.
            unsafe { device.CreatePixelShader(bytes(&code), None, Some(&mut shader))? };
            shader.ok_or_else(Error::from_thread)
        };
        Ok(Turner {
            vertices: vertices.ok_or_else(Error::from_thread)?,
            pixels: [pixel(s!("turn1"))?, pixel(s!("turn2"))?, pixel(s!("turn3"))?],
            source: None,
        })
    }

    /// The texture the panel's frame goes into, RGBA8 of its size.
    pub fn source(&mut self, device: &ID3D11Device, width: u32, height: u32) -> Result<ID3D11Texture2D> {
        if let Some(source) = self.source.as_ref().filter(|source| source.size == (width, height)) {
            return Ok(source.texture.clone());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let (mut texture, mut view) = (None, None);
        // SAFETY: a full description and valid out-parameters.
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.as_ref().ok_or_else(Error::from_thread)?;
            device.CreateShaderResourceView(texture, None, Some(&mut view))?;
        }
        let texture = texture.ok_or_else(Error::from_thread)?;
        let view = view.ok_or_else(Error::from_thread)?;
        self.source = Some(Source { size: (width, height), texture: texture.clone(), view });
        Ok(texture)
    }

    /// Draws the source upright (`turns` 1–3) into `target`, which has the upright size. Nothing of the context
    /// stays bound, so a swap chain can resize.
    pub fn draw(
        &self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        target: &ID3D11Texture2D,
        turns: u8,
    ) -> Result<()> {
        let source = self.source.as_ref().ok_or_else(Error::from_thread)?;
        let (width, height) = upright(source.size.0, source.size.1, turns);
        let shader = &self.pixels[usize::from(turns.clamp(1, 3) - 1)];
        let viewport =
            D3D11_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() };
        let mut view: Option<ID3D11RenderTargetView> = None;
        // SAFETY: all objects are of `device`; the state set here is cleared before returning.
        unsafe {
            device.CreateRenderTargetView(target, None, Some(&mut view))?;
            context.OMSetRenderTargets(Some(&[view]), None);
            context.RSSetViewports(Some(&[viewport]));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertices, None);
            context.PSSetShader(shader, None);
            context.PSSetShaderResources(0, Some(&[Some(source.view.clone())]));
            context.Draw(3, 0);
            context.ClearState();
        }
        Ok(())
    }
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    // SAFETY: the source pointer and length are those of a constant; the names are NUL-terminated literals.
    unsafe {
        D3DCompile(
            SHADER.as_ptr() as *const c_void,
            SHADER.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut code,
            None,
        )?;
    }
    code.ok_or_else(Error::from_thread)
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob owns `GetBufferSize` bytes at `GetBufferPointer` for as long as it lives.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}

#[cfg(test)]
mod tests;
