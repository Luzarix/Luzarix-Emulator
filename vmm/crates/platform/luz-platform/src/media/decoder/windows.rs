// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A decoder of Media Foundation fed with access units.

use std::mem::ManuallyDrop;

use windows::Win32::Media::MediaFoundation::{
    IMFSample, IMFTransform, MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_STREAM_CHANGE, MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_COMMAND_FLUSH,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_TYPE,
    MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
};

use super::pictures::{Layout, Reader};
use super::{Codec, Picture, gpu, transform};
use crate::media::mft::error;
use crate::media::samples;
use crate::media::session::Session;

/// How much memory of pictures is kept for the next ones.
const MOST_SPARE: usize = 4;

pub(super) fn hardware_codecs() -> Result<Vec<Codec>, String> {
    let _session = Session::start()?;
    let Some((_device, codecs)) = gpu::decoding_device()? else {
        return Ok(Vec::new());
    };
    let known = |codec: &Codec| transform::found(*codec).is_ok_and(|found| !found.is_empty());
    Ok(codecs.into_iter().filter(known).collect())
}

/// What one `ProcessOutput` brought.
enum Output {
    Picture(IMFSample),
    /// The pictures have another size or format from now on.
    Changed,
    MoreInput,
}

pub(super) struct Decoder {
    transform: IMFTransform,
    reader: Reader,
    layout: Option<Layout>,
    spare: Vec<Vec<u8>>,
    // Released last: the interfaces above belong to it.
    _session: Session,
}

impl Decoder {
    pub(super) fn open(codec: Codec, width: u32, height: u32) -> Result<Decoder, String> {
        let session = Session::start()?;
        let (device, codecs) =
            gpu::decoding_device()?.ok_or("no graphics card here decodes videos")?;
        if !codecs.contains(&codec) {
            return Err(format!(
                "the graphics card has no decoder for {}",
                codec.name()
            ));
        }
        Ok(Decoder {
            transform: transform::open(codec, &device, width, height)?,
            reader: Reader::new(&device)?,
            layout: None,
            spare: Vec::new(),
            _session: session,
        })
    }

    pub(super) fn decode(
        &mut self,
        unit: &[u8],
        time: i64,
        shown: &mut dyn FnMut(Picture),
    ) -> Result<(), String> {
        let sample = samples::sample(unit, time, 0)?;
        // SAFETY: a sample of ours into the only input stream; the decoder keeps its own reference.
        let mut taken = unsafe { self.transform.ProcessInput(0, &sample, 0) };
        if taken.as_ref().is_err_and(|e| e.code() == MF_E_NOTACCEPTING) {
            self.take(shown)?;
            // SAFETY: as above.
            taken = unsafe { self.transform.ProcessInput(0, &sample, 0) };
        }
        taken.map_err(|e| error("the decoder refused a part of the video", e))?;
        self.take(shown)
    }

    pub(super) fn drain(&mut self, shown: &mut dyn FnMut(Picture)) -> Result<(), String> {
        self.tell(MFT_MESSAGE_NOTIFY_END_OF_STREAM)?;
        self.tell(MFT_MESSAGE_COMMAND_DRAIN)?;
        self.take(shown)?;
        self.tell(MFT_MESSAGE_NOTIFY_START_OF_STREAM)
    }

    pub(super) fn flush(&mut self) -> Result<(), String> {
        self.tell(MFT_MESSAGE_COMMAND_FLUSH)?;
        self.tell(MFT_MESSAGE_NOTIFY_START_OF_STREAM)
    }

    pub(super) fn reuse(&mut self, nv12: Vec<u8>) {
        if self.spare.len() < MOST_SPARE {
            self.spare.push(nv12);
        }
    }

    fn tell(&self, message: MFT_MESSAGE_TYPE) -> Result<(), String> {
        // SAFETY: a message without an argument to our transform.
        unsafe { self.transform.ProcessMessage(message, 0) }.map_err(|e| error("decoder", e))
    }

    /// Gives every picture that is complete to `shown`.
    fn take(&mut self, shown: &mut dyn FnMut(Picture)) -> Result<(), String> {
        loop {
            match self.output()? {
                Output::MoreInput => return Ok(()),
                Output::Changed => {
                    let kind = transform::choose_output(&self.transform)?;
                    self.layout = Some(Layout::of(&kind)?);
                }
                Output::Picture(sample) => {
                    let layout = self.layout()?;
                    // SAFETY: a getter on a live sample.
                    let time = unsafe { sample.GetSampleTime() }.unwrap_or(0);
                    let memory = self.spare.pop().unwrap_or_default();
                    let nv12 = self.reader.read(&sample, &layout, memory)?;
                    shown(Picture {
                        time,
                        width: layout.width,
                        height: layout.height,
                        colour: layout.colour,
                        nv12,
                    });
                }
            }
        }
    }

    /// The layout of the pictures; a decoder that never said it changed has the one of its first type.
    fn layout(&mut self) -> Result<Layout, String> {
        if let Some(layout) = self.layout {
            return Ok(layout);
        }
        // SAFETY: a getter on our transform.
        let kind = unsafe { self.transform.GetOutputCurrentType(0) }
            .map_err(|e| error("output type", e))?;
        let layout = Layout::of(&kind)?;
        self.layout = Some(layout);
        Ok(layout)
    }

    fn output(&self) -> Result<Output, String> {
        // SAFETY: a getter on our transform.
        let info = unsafe { self.transform.GetOutputStreamInfo(0) }
            .map_err(|e| error("output stream", e))?;
        if info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 == 0 {
            return Err("the graphics card does not decode this stream".into());
        }
        let mut output = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(None),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0u32;
        // SAFETY: one output buffer for stream 0; what the decoder leaves in it is taken back into Rust ownership below.
        let result = unsafe { self.transform.ProcessOutput(0, &mut output, &mut status) };
        let [buffer] = output;
        let sample = ManuallyDrop::into_inner(buffer.pSample);
        drop(ManuallyDrop::into_inner(buffer.pEvents));
        match result {
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Output::MoreInput),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Output::Changed),
            Err(e) => Err(error("the video could not be decoded", e)),
            Ok(()) => sample
                .map(Output::Picture)
                .ok_or_else(|| "the decoder gave no picture".into()),
        }
    }
}
