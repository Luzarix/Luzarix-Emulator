// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What DXGI knows of the host's adapters: the one preferred for high performance (the discrete GPU of a
//! laptop) and an adapter's video memory.

/// Video memory of one adapter, MB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoMemory {
    /// Its dedicated memory.
    pub total_mb: u64,
    /// The budget Windows gives a new process now; `None` where DXGI cannot say.
    pub available_mb: Option<u64>,
}

/// LUID of the first hardware adapter in DXGI's high-performance order; `None` without DXGI 1.6.
pub fn preferred_luid() -> Option<u64> {
    #[cfg(windows)]
    {
        sys::preferred_luid()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Video memory of the adapter `luid`; `None` when there is no such adapter or no DXGI.
pub fn video_memory(luid: u64) -> Option<VideoMemory> {
    #[cfg(windows)]
    {
        sys::video_memory(luid)
    }
    #[cfg(not(windows))]
    {
        let _ = luid;
        None
    }
}

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::LUID;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter1,
        IDXGIAdapter3, IDXGIFactory6,
    };
    use windows::core::Interface;

    use super::VideoMemory;

    fn factory() -> Option<IDXGIFactory6> {
        // SAFETY: creates a factory; no pointers of ours are kept by it.
        unsafe { CreateDXGIFactory1::<IDXGIFactory6>() }.ok()
    }

    /// A LUID as Vulkan's eight bytes read: the low part first.
    fn number(luid: LUID) -> u64 {
        (u64::from(luid.HighPart.cast_unsigned()) << 32) | u64::from(luid.LowPart)
    }

    pub(super) fn preferred_luid() -> Option<u64> {
        let factory = factory()?;
        for index in 0..16 {
            // SAFETY: a live factory; the call returns an adapter or an error.
            let adapter: IDXGIAdapter1 = unsafe {
                factory.EnumAdapterByGpuPreference(index, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)
            }
            .ok()?;
            // SAFETY: a live adapter; the description is returned by value.
            let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
                continue;
            };
            if description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0.cast_unsigned() == 0 {
                return Some(number(description.AdapterLuid));
            }
        }
        None
    }

    pub(super) fn video_memory(luid: u64) -> Option<VideoMemory> {
        let factory = factory()?;
        let id = LUID {
            LowPart: luid as u32,
            HighPart: ((luid >> 32) as u32).cast_signed(),
        };
        // SAFETY: a live factory; the call returns the adapter or an error.
        let adapter: IDXGIAdapter1 = unsafe { factory.EnumAdapterByLuid(id) }.ok()?;
        // SAFETY: a live adapter; the description is returned by value.
        let description = unsafe { adapter.GetDesc1() }.ok()?;
        let total_mb = description.DedicatedVideoMemory as u64 >> 20;
        let available_mb = adapter.cast::<IDXGIAdapter3>().ok().and_then(|adapter| {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: node 0, local segment group; `info` is writable.
            unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }
                .ok()
                .map(|()| info.Budget >> 20)
        });
        Some(VideoMemory {
            total_mb,
            available_mb,
        })
    }
}
