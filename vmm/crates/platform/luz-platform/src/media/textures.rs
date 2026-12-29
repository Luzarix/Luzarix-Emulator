// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Shared GPU textures of a frame ring (`lfr` 1.1, ADR 0017, `docs/frames.md`): the textures `<ring>-t<i>` and the fence
//! `<ring>-f` a writer shares by name. A presenter samples or copies them on the GPU after a GPU-side wait; pixels are read
//! back only on request (screenshots).

use windows::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_OPENSYNCOBJECTNTHANDLEFROMNAME, D3DKMTOpenSyncObjectNtHandleFromName,
};
use windows::Win32::Foundation::{
    CloseHandle, GENERIC_ALL, HANDLE, HMODULE, LUID, OBJ_CASE_INSENSITIVE, UNICODE_STRING,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11Device1, ID3D11Device5, ID3D11DeviceContext, ID3D11DeviceContext4, ID3D11Fence,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_SHARED_RESOURCE_READ, IDXGIAdapter, IDXGIDevice, IDXGIFactory4,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::{HSTRING, Interface, PWSTR};

/// The textures and the fence of one ring, opened on a D3D11 device of their adapter.
pub struct SharedTextures {
    device: ID3D11Device,
    context: ID3D11DeviceContext4,
    textures: Vec<ID3D11Texture2D>,
    fence: ID3D11Fence,
    width: u32,
    height: u32,
    staging: Option<ID3D11Texture2D>,
}

fn error(what: &str, error: windows::core::Error) -> String {
    format!("{what}: {error}")
}

/// The LUID of the adapter a D3D11 device runs on.
pub fn device_adapter_luid(device: &ID3D11Device) -> Result<u64, String> {
    // SAFETY: plain COM calls on interfaces we hold.
    unsafe {
        let adapter = device
            .cast::<IDXGIDevice>()
            .and_then(|dxgi| dxgi.GetAdapter())
            .map_err(|e| error("adapter", e))?;
        let desc = adapter.GetDesc().map_err(|e| error("adapter", e))?;
        Ok(luid_value(desc.AdapterLuid))
    }
}

/// Opens a named shared graphics sync object (a fence) (`Local\<name>` or `Global\<name>`) as an NT handle, as D3D12's
/// `OpenSharedHandleByName` does, without a D3D12 device (whose release takes seconds in some drivers).
fn open_named_fence(name: &str) -> Result<HANDLE, String> {
    let path = if let Some(local) = name.strip_prefix("Local\\") {
        let mut session = 0u32;
        // SAFETY: writes one u32.
        unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }
            .map_err(|e| error("session", e))?;
        if session == 0 {
            format!(r"\BaseNamedObjects\{local}")
        } else {
            format!(r"\Sessions\{session}\BaseNamedObjects\{local}")
        }
    } else {
        format!(
            r"\BaseNamedObjects\{}",
            name.strip_prefix(r"Global\").unwrap_or(name)
        )
    };
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    let bytes = (wide.len() * 2) as u16;
    let unicode = UNICODE_STRING {
        Length: bytes,
        MaximumLength: bytes,
        Buffer: PWSTR(wide.as_mut_ptr()),
    };
    let mut attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        ObjectName: &unicode,
        Attributes: OBJ_CASE_INSENSITIVE,
        ..Default::default()
    };
    let mut open = D3DKMT_OPENSYNCOBJECTNTHANDLEFROMNAME {
        dwDesiredAccess: GENERIC_ALL.0,
        pObjAttrib: &mut attributes,
        hNtHandle: HANDLE::default(),
    };
    // SAFETY: the name buffer and the attributes outlive the call; the handle comes back to us.
    let status = unsafe { D3DKMTOpenSyncObjectNtHandleFromName(&mut open) };
    if status.is_err() {
        return Err(format!("shared fence {name}: NTSTATUS {:#x}", status.0));
    }
    Ok(open.hNtHandle)
}

fn luid_value(luid: LUID) -> u64 {
    u64::from(luid.LowPart) | (luid.HighPart as u32 as u64) << 32
}

impl SharedTextures {
    /// Opens `count` textures and the fence of `ring` on a new device of adapter `luid`.
    pub fn open(ring: &str, luid: u64, count: u32) -> Result<SharedTextures, String> {
        // SAFETY: plain COM calls; out-parameters are locals that outlive the calls.
        let device = unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1().map_err(|e| error("DXGI", e))?;
            let adapter: IDXGIAdapter = factory
                .EnumAdapterByLuid(LUID {
                    LowPart: luid as u32,
                    HighPart: (luid >> 32) as i32,
                })
                .map_err(|e| error("adapter of the textures", e))?;
            let mut device = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .map_err(|e| error("Direct3D 11", e))?;
            device.ok_or("Direct3D 11: no device")?
        };
        SharedTextures::open_on(&device, ring, count)
    }

    /// Opens `count` textures and the fence of `ring` on `device`, which must run on the textures' adapter.
    pub fn open_on(
        device: &ID3D11Device,
        ring: &str,
        count: u32,
    ) -> Result<SharedTextures, String> {
        // SAFETY: plain COM calls on interfaces we hold; the named handle of the fence is closed once
        // the D3D11 fence holds its own reference.
        unsafe {
            let device1: ID3D11Device1 = device.cast().map_err(|e| error("Direct3D 11.1", e))?;
            let device5: ID3D11Device5 = device.cast().map_err(|e| error("Direct3D 11.4", e))?;
            let mut textures = Vec::new();
            for index in 0..count {
                let texture: ID3D11Texture2D = device1
                    .OpenSharedResourceByName(
                        &HSTRING::from(format!("{ring}-t{index}")),
                        DXGI_SHARED_RESOURCE_READ.0,
                    )
                    .map_err(|e| error("shared texture", e))?;
                textures.push(texture);
            }
            // D3D11 opens shared fences by handle only.
            let handle = open_named_fence(&format!("{ring}-f"))?;
            let mut fence: Option<ID3D11Fence> = None;
            let opened = device5.OpenSharedFence(handle, &mut fence);
            let _ = CloseHandle(handle);
            opened.map_err(|e| error("shared fence", e))?;
            let fence = fence.ok_or("shared fence: none")?;
            let context: ID3D11DeviceContext4 = device
                .GetImmediateContext()
                .and_then(|context: ID3D11DeviceContext| context.cast())
                .map_err(|e| error("Direct3D 11.4", e))?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            textures[0].GetDesc(&mut desc);
            Ok(SharedTextures {
                device: device.clone(),
                context,
                textures,
                fence,
                width: desc.Width,
                height: desc.Height,
                staging: None,
            })
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The texture `index`, for a presenter that copies or samples it after [`SharedTextures::wait`].
    pub fn texture(&self, index: u32) -> Option<&ID3D11Texture2D> {
        self.textures.get(index as usize)
    }

    /// Makes the device's next GPU work wait until the frame of `fence_value` is complete.
    pub fn wait(&self, fence_value: u64) -> Result<(), String> {
        // SAFETY: a queued GPU-side wait on our fence.
        unsafe { self.context.Wait(&self.fence, fence_value) }.map_err(|e| error("fence wait", e))
    }

    /// Reads texture `index` back once the fence reaches `fence_value`: `height` rows of `width × 4` bytes (RGBA).
    pub fn read_pixels(
        &mut self,
        index: u32,
        fence_value: u64,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        let texture = self
            .textures
            .get(index as usize)
            .ok_or("no such texture")?
            .clone();
        let staging = self.staging()?;
        self.wait(fence_value)?;
        let row = self.width as usize * 4;
        out.resize(row * self.height as usize, 0);
        // SAFETY: the staging texture is ours; Map waits for the copy and gives `RowPitch`-sized rows of
        // `height` rows, read before Unmap.
        unsafe {
            self.context.CopyResource(&staging, &texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| error("map", e))?;
            for y in 0..self.height as usize {
                let src = std::slice::from_raw_parts(
                    (mapped.pData as *const u8).add(y * mapped.RowPitch as usize),
                    row,
                );
                out[y * row..(y + 1) * row].copy_from_slice(src);
            }
            self.context.Unmap(&staging, 0);
        }
        Ok(())
    }

    fn staging(&mut self) -> Result<ID3D11Texture2D, String> {
        if let Some(staging) = &self.staging {
            return Ok(staging.clone());
        }
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: plain COM calls; the out-parameter is a local.
        let staging = unsafe {
            self.textures[0].GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))
                .map_err(|e| error("staging texture", e))?;
            staging.ok_or("staging texture: none")?
        };
        self.staging = Some(staging.clone());
        Ok(staging)
    }
}
