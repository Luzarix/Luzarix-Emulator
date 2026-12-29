// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! D3D11 presenter of one screen window: the frame goes from the ring's shared memory straight into
//! the swap chain's back buffer (one upload by the driver, no copy on the CPU side) — or, with a GPU-rendered
//! device, from the ring's shared texture by a GPU copy (lfr 1.1) — and DXGI stretches the buffer to the window. Flip model, frame latency 1, no vsync wait: the newest frame reaches the
//! next desktop composition.

use std::ffi::c_void;

use luz_platform::media::textures::{SharedTextures, device_adapter_luid};

use windows::Win32::Foundation::{HMODULE, HWND, LUID};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice1,
    IDXGIFactory2, IDXGIFactory4, IDXGISwapChain1,
};
use windows::core::{Interface, Result};

use super::turn::{self, Turner};

pub struct Presenter {
    hwnd: HWND,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    factory: IDXGIFactory2,
    swap_chain: Option<IDXGISwapChain1>,
    size: (u32, u32),
    /// Quarter turns of the picture on the panel; 0: the frame is copied to the screen as it is.
    turns: u8,
    /// Made at the first turned frame.
    turner: Option<Turner>,
}

impl Presenter {
    /// A hardware device, or WARP (software) when there is no usable GPU.
    pub fn new(hwnd: HWND) -> Result<Presenter> {
        let (device, context) =
            create_device(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create_device(None, D3D_DRIVER_TYPE_WARP))?;
        Presenter::with(hwnd, device, context)
    }

    /// A device on the adapter `luid`: the GPU that renders a device's frames (ADR 0018). On a laptop with two
    /// GPUs that may not be the one driving the screen; DXGI presents across adapters, the frame stays on its GPU.
    pub fn on_adapter(hwnd: HWND, luid: u64) -> Result<Presenter> {
        // SAFETY: plain COM calls; the LUID is a value.
        let adapter: IDXGIAdapter = unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
            factory.EnumAdapterByLuid(LUID { LowPart: luid as u32, HighPart: (luid >> 32) as i32 })?
        };
        let (device, context) = create_device(Some(&adapter), D3D_DRIVER_TYPE_UNKNOWN)?;
        Presenter::with(hwnd, device, context)
    }

    /// The window this presenter draws into.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Lets the window go: a flip-model window takes one swap chain at a time.
    pub fn release(&mut self) {
        self.swap_chain = None;
        // SAFETY: plain calls on our own context; destruction of the released swap chain is not deferred.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }

    fn with(hwnd: HWND, device: ID3D11Device, context: ID3D11DeviceContext) -> Result<Presenter> {
        let dxgi: IDXGIDevice1 = device.cast()?;
        // SAFETY: plain COM calls on interfaces we own.
        let factory: IDXGIFactory2 = unsafe {
            dxgi.SetMaximumFrameLatency(1)?;
            let adapter: IDXGIAdapter = dxgi.GetAdapter()?;
            adapter.GetParent()?
        };
        Ok(Presenter { hwnd, device, context, factory, swap_chain: None, size: (0, 0), turns: 0, turner: None })
    }

    /// How the next frames are turned on the panel (`display.info`).
    pub fn set_turns(&mut self, turns: u8) {
        self.turns = turns % 4;
    }

    /// Uploads one frame (`height` rows of `stride` bytes, RGBX) and presents it.
    ///
    /// # Safety
    /// `pixels` must point to `stride × height` readable bytes for the duration of the call.
    pub unsafe fn present(&mut self, pixels: *const u8, width: u32, height: u32, stride: u32) -> Result<()> {
        if self.turns != 0 {
            let source = self.turn_source(width, height)?;
            // SAFETY: the caller guarantees the source bytes; they are copied before the call returns.
            unsafe { self.context.UpdateSubresource(&source, 0, None, pixels as *const c_void, stride, 0) };
            return self.present_turned(width, height);
        }
        let swap_chain = self.swap_chain_for(width, height)?;
        // SAFETY: buffer 0 of a flip-model swap chain is its current back buffer; the caller guarantees
        // the source bytes; UpdateSubresource copies them into the texture before returning.
        unsafe {
            let back: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            self.context.UpdateSubresource(&back, 0, None, pixels as *const c_void, stride, 0);
            swap_chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    /// The LUID of the presenter's GPU: a ring's shared textures are used only on the same adapter.
    pub fn adapter_luid(&self) -> Option<u64> {
        device_adapter_luid(&self.device).ok()
    }

    /// Opens the shared textures of `ring` (lfr 1.1) on the presenter's device.
    pub fn open_textures(&self, ring: &str, count: u32) -> std::result::Result<SharedTextures, String> {
        SharedTextures::open_on(&self.device, ring, count)
    }

    /// Presents texture `index` once the ring's fence reaches `fence_value`: a wait queued on the GPU and a
    /// GPU copy into the back buffer; no pixel goes through the CPU.
    pub fn present_texture(
        &mut self,
        textures: &SharedTextures,
        index: u32,
        fence_value: u64,
    ) -> std::result::Result<(), String> {
        let (width, height) = textures.size();
        let texture = textures.texture(index).ok_or("no such texture")?;
        if self.turns != 0 {
            let source = self.turn_source(width, height).map_err(|error| error.to_string())?;
            textures.wait(fence_value)?;
            // SAFETY: both textures are RGBA8 of the frame's size on this device.
            unsafe { self.context.CopyResource(&source, texture) };
            return self.present_turned(width, height).map_err(|error| error.to_string());
        }
        let swap_chain = self.swap_chain_for(width, height).map_err(|error| error.to_string())?;
        textures.wait(fence_value)?;
        // SAFETY: buffer 0 of a flip-model swap chain is its current back buffer; both textures are
        // RGBA8 of the same size; the copy runs after the queued fence wait on the same device.
        unsafe {
            let back: ID3D11Texture2D = swap_chain.GetBuffer(0).map_err(|error| error.to_string())?;
            self.context.CopyResource(&back, texture);
            swap_chain.Present(0, DXGI_PRESENT(0)).ok().map_err(|error| error.to_string())
        }
    }

    fn turn_source(&mut self, width: u32, height: u32) -> Result<ID3D11Texture2D> {
        let turner = match &mut self.turner {
            Some(turner) => turner,
            empty => empty.insert(Turner::new(&self.device)?),
        };
        turner.source(&self.device, width, height)
    }

    /// Draws the turner's source upright into a swap chain of the turned size, and presents it.
    fn present_turned(&mut self, width: u32, height: u32) -> Result<()> {
        let (width, height) = turn::upright(width, height, self.turns);
        let swap_chain = self.swap_chain_for(width, height)?;
        // SAFETY: buffer 0 of a flip-model swap chain is its current back buffer; no reference to it is kept.
        unsafe {
            let back: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            if let Some(turner) = &self.turner {
                turner.draw(&self.device, &self.context, &back, self.turns)?;
            }
            swap_chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    fn swap_chain_for(&mut self, width: u32, height: u32) -> Result<IDXGISwapChain1> {
        if let Some(swap_chain) = &self.swap_chain {
            if self.size == (width, height) {
                return Ok(swap_chain.clone());
            }
            // SAFETY: no back buffer reference is held between frames.
            unsafe {
                swap_chain.ResizeBuffers(2, width, height, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))?;
            }
            self.size = (width, height);
            return Ok(swap_chain.clone());
        }
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        // SAFETY: `hwnd` is the screen window, alive until the render thread has stopped.
        let swap_chain = unsafe {
            let swap_chain = self.factory.CreateSwapChainForHwnd(&self.device, self.hwnd, &desc, None, None)?;
            self.factory.MakeWindowAssociation(self.hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            swap_chain
        };
        self.swap_chain = Some(swap_chain.clone());
        self.size = (width, height);
        Ok(swap_chain)
    }
}

fn create_device(
    adapter: Option<&IDXGIAdapter>,
    driver: D3D_DRIVER_TYPE,
) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let levels: [D3D_FEATURE_LEVEL; 3] = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
    let mut device = None;
    let mut context = None;
    // SAFETY: out-parameters are valid; the given adapter or the default one, no software module.
    unsafe {
        D3D11CreateDevice(
            adapter,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    match (device, context) {
        (Some(device), Some(context)) => Ok((device, context)),
        _ => Err(windows::core::Error::from_thread()),
    }
}
