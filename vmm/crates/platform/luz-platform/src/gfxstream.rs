// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `gfxstream_backend.dll` started once the way crosvm starts it for a device, and torn down: the functional
//! check of the GPU path (ADR 0018). Run it in a process of its own, as a broken driver crashes it.
//!
//! gfxstream picks the GPU by the environment variable `ANDROID_EMU_VK_SELECT_GPU` (the loader's index), so the
//! caller sets it for that process.

use std::path::Path;

/// Receives gfxstream's error and warning lines; called from its threads.
pub type LineSink = fn(&str);

/// Starts the renderer and tears it down; the error says what failed. gfxstream may be started once per
/// process.
pub fn start_once(backend: &Path, on_line: LineSink) -> Result<(), String> {
    #[cfg(windows)]
    {
        sys::start_once(backend, on_line)
    }
    #[cfg(not(windows))]
    {
        let _ = (backend, on_line);
        Err("gfxstream is not supported on this system".to_string())
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::{CStr, c_char, c_void};
    use std::mem::transmute;
    use std::path::Path;
    use std::sync::OnceLock;

    use super::LineSink;
    use crate::library::{Export, Library};

    /// `STREAM_RENDERER_FLAGS`: USE_EGL | USE_SURFACELESS | USE_VK (crosvm `--gpu backend=gfxstream,
    /// egl=true,surfaceless=true,gles=false` with the gfxstream-vulkan context).
    const FLAGS: u64 = (1 << 0) | (1 << 3) | (1 << 5);
    const PARAM_USER_DATA: u64 = 1;
    const PARAM_FLAGS: u64 = 2;
    const PARAM_FENCE: u64 = 3;
    const PARAM_WIDTH: u64 = 4;
    const PARAM_HEIGHT: u64 = 5;
    const PARAM_DEBUG: u64 = 6;
    const DEBUG_ERROR: u32 = 1;
    const DEBUG_WARN: u32 = 2;

    static SINK: OnceLock<LineSink> = OnceLock::new();

    #[repr(C)]
    struct Param {
        key: u64,
        value: u64,
    }

    #[repr(C)]
    struct Debug {
        debug_type: u32,
        message: *const c_char,
    }

    type Init = unsafe extern "C" fn(*const Param, u64) -> i32;
    type Teardown = unsafe extern "C" fn();

    unsafe extern "C" fn on_fence(_user: *mut c_void, _fence: *const c_void) {}

    unsafe extern "C" fn on_debug(_user: *mut c_void, debug: *const Debug) {
        // SAFETY: gfxstream passes null or a record that lives through this call.
        let Some(debug) = (unsafe { debug.as_ref() }) else {
            return;
        };
        if !matches!(debug.debug_type, DEBUG_ERROR | DEBUG_WARN) || debug.message.is_null() {
            return;
        }
        // SAFETY: a non-null message is a NUL-terminated string that lives through this call.
        let message = unsafe { CStr::from_ptr(debug.message) }.to_string_lossy();
        if let Some(sink) = SINK.get() {
            sink(message.trim());
        }
    }

    pub(super) fn start_once(backend: &Path, on_line: LineSink) -> Result<(), String> {
        let _ = SINK.set(on_line);
        let library = Library::at(backend)
            .map_err(|error| format!("{} did not load: {error}", backend.display()))?;
        let export = |name: &CStr| {
            library
                .export(name)
                .map_err(|error| format!("{name:?} is missing: {error}"))
        };
        // SAFETY: the signatures of gfxstream's `virtio-gpu-gfxstream-renderer.h`.
        let (init, teardown) = unsafe {
            (
                transmute::<Export, Init>(export(c"stream_renderer_init")?),
                transmute::<Export, Teardown>(export(c"stream_renderer_teardown")?),
            )
        };
        let fence: unsafe extern "C" fn(*mut c_void, *const c_void) = on_fence;
        let debug: unsafe extern "C" fn(*mut c_void, *const Debug) = on_debug;
        let param = |key, value| Param { key, value };
        let params = [
            param(PARAM_USER_DATA, 0),
            param(PARAM_FLAGS, FLAGS),
            param(PARAM_FENCE, fence as usize as u64),
            param(PARAM_WIDTH, 720),
            param(PARAM_HEIGHT, 1280),
            param(PARAM_DEBUG, debug as usize as u64),
        ];
        // SAFETY: `params` holds six key-value pairs; the callbacks are functions of this module.
        let code = unsafe { init(params.as_ptr(), params.len() as u64) };
        if code != 0 {
            return Err(format!("stream_renderer_init returned {code}"));
        }
        // SAFETY: the renderer is started; nothing of it is used afterwards.
        unsafe { teardown() };
        Ok(())
    }
}
