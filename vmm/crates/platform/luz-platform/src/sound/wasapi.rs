// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! WASAPI in shared mode: the audio engine asks for a buffer (or offers one) with an event.

mod device;

use std::slice;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, IAudioCaptureClient, IAudioRenderClient, eCapture, eRender,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};
use windows::core::w;

use super::{CHANNELS, Fill, Take};
use crate::com::Com;
use device::Opened;

enum Work {
    Play(Fill),
    Record(Take),
}

/// A stream on a thread of its own.
pub struct Stream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    pub fn play(rate: u32, title: &str, fill: Fill) -> Result<Stream, String> {
        Self::start(rate, title, Work::Play(fill))
    }

    pub fn record(rate: u32, title: &str, take: Take) -> Result<Stream, String> {
        Self::start(rate, title, Work::Record(take))
    }

    pub fn runs(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }

    fn start(rate: u32, title: &str, work: Work) -> Result<Stream, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (opened, result) = channel();
        let (ended, title) = (stop.clone(), title.to_string());
        let thread = thread::Builder::new()
            .name("sound".into())
            .spawn(move || run(rate, &title, work, &ended, &opened))
            .map_err(|e| e.to_string())?;
        let stream = Stream {
            stop,
            thread: Some(thread),
        };
        // The thread always answers, or it is gone and the channel with it.
        result.recv().map_err(|e| e.to_string())??;
        Ok(stream)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread of a stream: says on `opened` whether it plays or records, then does so.
fn run(rate: u32, title: &str, work: Work, stop: &AtomicBool, opened: &Sender<Result<(), String>>) {
    let com = match Com::start() {
        Ok(com) => com,
        Err(error) => {
            let _ = opened.send(Err(error));
            return;
        }
    };
    let mut task = 0;
    // SAFETY: a plain call for this thread; its handle is given back below.
    let priority = unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task) };
    let result = match work {
        Work::Play(fill) => play(rate, title, fill, stop, opened),
        Work::Record(take) => record(rate, title, take, stop, opened),
    };
    if let Err(error) = result {
        // After a good start nobody listens any more: the caller sees that the thread is gone.
        let _ = opened.send(Err(error.message()));
    }
    if let Ok(priority) = priority {
        // SAFETY: the handle the call above returned on this thread.
        let _ = unsafe { AvRevertMmThreadCharacteristics(priority) };
    }
    drop(com);
}

fn play(
    rate: u32,
    title: &str,
    mut fill: Fill,
    stop: &AtomicBool,
    opened: &Sender<Result<(), String>>,
) -> windows::core::Result<()> {
    let device = Opened::open(eRender, rate, title)?;
    // SAFETY: COM calls on a live, initialized client.
    let (size, render) = unsafe {
        let render: IAudioRenderClient = device.client.GetService()?;
        (device.client.GetBufferSize()?, render)
    };
    let _ = opened.send(Ok(()));
    device.each(stop, || {
        // SAFETY: GetBuffer returns room for `free` frames of the format set above, which ReleaseBuffer gives back; the
        // slice is not used after that.
        unsafe {
            let free = size - device.client.GetCurrentPadding()?;
            if free > 0 {
                let data = render.GetBuffer(free)?;
                fill(slice::from_raw_parts_mut(
                    data.cast(),
                    free as usize * CHANNELS,
                ));
                render.ReleaseBuffer(free, 0)?;
            }
        }
        Ok(())
    })
}

fn record(
    rate: u32,
    title: &str,
    mut take: Take,
    stop: &AtomicBool,
    opened: &Sender<Result<(), String>>,
) -> windows::core::Result<()> {
    let device = Opened::open(eCapture, rate, title)?;
    // SAFETY: a COM call on a live, initialized client.
    let capture: IAudioCaptureClient = unsafe { device.client.GetService() }?;
    let _ = opened.send(Ok(()));
    let mut silence = Vec::new();
    device.each(stop, || {
        // SAFETY: GetBuffer returns `frames` frames of the format set above until ReleaseBuffer; the slice is not used
        // after that. A packet marked silent is not read.
        unsafe {
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let samples = frames as usize * CHANNELS;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    silence.resize(samples, 0.0);
                    take(&silence);
                } else {
                    take(slice::from_raw_parts(data.cast(), samples));
                }
                capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    })
}
