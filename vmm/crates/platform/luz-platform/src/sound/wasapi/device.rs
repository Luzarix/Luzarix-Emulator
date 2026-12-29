// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The default device of the computer, opened for one stream.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, EDataFlow,
    IAudioClient, IAudioSessionControl, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, eConsole,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::HSTRING;

use super::super::CHANNELS;

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const FRAME_BYTES: u16 = (CHANNELS * size_of::<f32>()) as u16;
/// The engine's buffer in units of 100 ns: 30 ms, so that a busy computer does not make gaps.
const BUFFER: i64 = 300_000;
/// How often the thread looks whether it is to end.
const STEP_MS: u32 = 200;
/// How often it looks whether another device became the default one.
const DEFAULT_EVERY: Duration = Duration::from_secs(2);

/// An event of the audio engine.
struct Ready(HANDLE);

impl Drop for Ready {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own and is not used after it.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An opened device; the fields go in this order, the event last.
pub struct Opened {
    pub client: IAudioClient,
    enumerator: IMMDeviceEnumerator,
    flow: EDataFlow,
    id: String,
    ready: Ready,
}

fn default_device(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
) -> windows::core::Result<(IMMDevice, String)> {
    // SAFETY: COM calls on a live interface; the returned string is copied and freed once.
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole)?;
        let text = device.GetId()?;
        let id = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Ok((device, id))
    }
}

impl Opened {
    pub fn open(flow: EDataFlow, rate: u32, title: &str) -> windows::core::Result<Opened> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(FRAME_BYTES),
            nBlockAlign: FRAME_BYTES,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // SAFETY: COM calls on this thread, which started COM; `format` and `ready` outlive the calls that take them, and
        // the event outlives the client (field order).
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let (device, id) = default_device(&enumerator, flow)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None)?;
            let ready = Ready(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(ready.0)?;
            // Only for the volume mixer: a stream without a name works as well.
            if let Ok(session) = client.GetService::<IAudioSessionControl>() {
                let _ = session.SetDisplayName(&HSTRING::from(title), std::ptr::null());
            }
            Ok(Opened {
                client,
                enumerator,
                flow,
                id,
                ready,
            })
        }
    }

    fn is_default(&self) -> bool {
        default_device(&self.enumerator, self.flow).is_ok_and(|(_, id)| id == self.id)
    }

    /// Calls `step` on every event of the engine, until `stop`, an error or another default device.
    pub fn each(
        &self,
        stop: &AtomicBool,
        mut step: impl FnMut() -> windows::core::Result<()>,
    ) -> windows::core::Result<()> {
        // SAFETY: a COM call on a live, initialized client.
        unsafe { self.client.Start() }?;
        let mut looked = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: waits for the event this value owns.
            let waited = unsafe { WaitForSingleObject(self.ready.0, STEP_MS) };
            if waited == WAIT_OBJECT_0 {
                step()?;
            } else if waited != WAIT_TIMEOUT {
                return Err(windows::core::Error::from_thread());
            }
            if looked.elapsed() >= DEFAULT_EVERY {
                looked = Instant::now();
                if !self.is_default() {
                    break;
                }
            }
        }
        // SAFETY: as above.
        unsafe { self.client.Stop() }
    }
}
