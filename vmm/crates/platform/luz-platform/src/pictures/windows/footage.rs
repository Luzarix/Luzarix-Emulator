// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Pictures one after another through Media Foundation's source reader: it decodes, scales and converts to NV12.

use std::path::Path;
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFAttributes, IMFMediaBuffer, IMFMediaSource, IMFMediaType, IMFSample,
    IMFSourceReader, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION,
    MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromMediaSource, MFCreateSourceReaderFromURL, MFMediaType_Video,
    MFVideoArea, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{Error, GUID, HRESULT, HSTRING, Interface, Result};

use super::super::{Picture, within};
use super::webcams;
use crate::media::session::Session;

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const ACCESS_DENIED: HRESULT = HRESULT(0x8007_0005_u32 as i32);
/// A webcam's picture is taken at this rate when it can.
const SMOOTH: u32 = 24;

/// Where the picture is in the bytes of a sample.
#[derive(Clone, Copy)]
struct Shape {
    width: usize,
    height: usize,
    /// Left, top, width and height of what is to be seen.
    seen: [usize; 4],
}

pub struct Footage {
    reader: IMFSourceReader,
    shape: Shape,
    /// Last: the reader is released before it.
    _session: Session,
}

/// Two numbers of 32 bits in one attribute.
fn pair(kind: &IMFMediaType, key: &GUID) -> Option<(u32, u32)> {
    // SAFETY: a plain getter; an attribute that is missing refuses.
    let value = unsafe { kind.GetUINT64(key) }.ok()?;
    Some(((value >> 32) as u32, value as u32))
}

/// The size a picture of `kind` is to be shown in: square pixels, as its camera was held.
fn shown_size(kind: &IMFMediaType) -> Option<(u32, u32)> {
    let (width, height) = pair(kind, &MF_MT_FRAME_SIZE)?;
    let (over, under) = pair(kind, &MF_MT_PIXEL_ASPECT_RATIO)
        .filter(|&(over, under)| over > 0 && under > 0)
        .unwrap_or((1, 1));
    let width = u64::from(width) * u64::from(over) / u64::from(under);
    let width = u32::try_from(width).ok()?;
    // SAFETY: as in `pair`.
    let turned = unsafe { kind.GetUINT32(&MF_MT_VIDEO_ROTATION) }.unwrap_or(0);
    Some(if turned % 180 == 0 {
        (width, height)
    } else {
        (height, width)
    })
}

impl Shape {
    fn of(reader: &IMFSourceReader) -> Result<Shape> {
        // SAFETY: getters on the reader's current type; the area is read into a value of its exact size.
        let (kind, area) = unsafe {
            let kind = reader.GetCurrentMediaType(VIDEO)?;
            let mut area = MFVideoArea::default();
            let bytes = std::slice::from_raw_parts_mut(
                (&raw mut area).cast::<u8>(),
                size_of::<MFVideoArea>(),
            );
            let known = kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None);
            (kind, known.is_ok().then_some(area))
        };
        let size = pair(&kind, &MF_MT_FRAME_SIZE).unwrap_or_default();
        let (width, height) = (size.0 as usize, size.1 as usize);
        let seen = area.map_or([0, 0, width, height], |area| {
            let side = |side: i32| usize::try_from(side).unwrap_or(0);
            [
                side(area.OffsetX.value.into()),
                side(area.OffsetY.value.into()),
                side(area.Area.cx),
                side(area.Area.cy),
            ]
        });
        Ok(Shape {
            width,
            height,
            seen,
        })
    }

    /// The part of `bytes` that is to be seen. A decoder may give more rows than the size says.
    fn cut(&self, bytes: &[u8]) -> Option<Picture> {
        if self.width == 0 || bytes.len() < self.width * self.height * 3 / 2 {
            return None;
        }
        let rows = bytes.len() * 2 / 3 / self.width;
        let [left, top, width, height] = self.seen.map(|side| side & !1);
        if left + width > self.width || top + height > self.height {
            return None;
        }
        let (luma, chroma) = bytes.split_at(self.width * rows);
        let mut nv12 = Vec::with_capacity(width * height * 3 / 2);
        for (plane, top, height) in [(luma, top, height), (chroma, top / 2, height / 2)] {
            for row in plane.chunks_exact(self.width).skip(top).take(height) {
                nv12.extend_from_slice(&row[left..left + width]);
            }
        }
        Picture::new(width, height, nv12)
    }
}

fn attributes() -> Result<IMFAttributes> {
    let mut attributes = None;
    // SAFETY: the call fills the option; the attribute lets the reader scale and convert.
    unsafe {
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes: IMFAttributes = attributes.ok_or_else(Error::empty)?;
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        Ok(attributes)
    }
}

/// Asks `reader` for NV12 with no side longer than `longest`.
fn set_output(reader: &IMFSourceReader, longest: u32) -> Result<()> {
    // SAFETY: COM calls on objects of ours; the type is complete before it is set.
    unsafe {
        let native = reader.GetCurrentMediaType(VIDEO)?;
        let (width, height) = shown_size(&native).ok_or_else(Error::empty)?;
        let (width, height) = within(width, height, longest);
        let output = MFCreateMediaType()?;
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        output.SetUINT64(
            &MF_MT_FRAME_SIZE,
            (u64::from(width) << 32) | u64::from(height),
        )?;
        output.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        reader.SetCurrentMediaType(VIDEO, None, &output)
    }
}

/// Of what the webcam offers: a smooth picture before a jerky one, then the largest that need not be scaled down.
fn choose_native(reader: &IMFSourceReader, longest: u32) -> Result<()> {
    // SAFETY: getters and one setter on a reader of ours; the list of types ends with an error.
    unsafe {
        let types = (0..).map_while(|at| reader.GetNativeMediaType(VIDEO, at).ok());
        let best = types.max_by_key(|kind| {
            let (width, height) = pair(kind, &MF_MT_FRAME_SIZE).unwrap_or_default();
            let (frames, seconds) = pair(kind, &MF_MT_FRAME_RATE).unwrap_or_default();
            let fits = width.max(height) <= longest;
            let area = i64::from(width) * i64::from(height);
            let rate = frames / seconds.max(1);
            (rate >= SMOOTH, fits, if fits { area } else { -area }, rate)
        });
        best.map_or(Ok(()), |kind| {
            reader.SetCurrentMediaType(VIDEO, None, &kind)
        })
    }
}

impl Footage {
    pub fn webcam(id: &str, longest: u32) -> std::result::Result<Footage, String> {
        let session = Session::start()?;
        let found = webcams::list(&session).map_err(|e| e.message())?;
        let found = found.into_iter().find(|(webcam, _)| webcam.id == id);
        let (_, activate) = found.ok_or("the webcam is not connected")?;
        // SAFETY: the reader takes the source over and shuts it down when it is released.
        let reader = unsafe {
            activate
                .ActivateObject::<IMFMediaSource>()
                .and_then(|source| MFCreateSourceReaderFromMediaSource(&source, &attributes()?))
        };
        let reader = reader.map_err(|e| webcam_error(&e))?;
        Footage::new(session, reader, longest, true).map_err(|e| webcam_error(&e))
    }

    pub fn file(path: &Path, longest: u32) -> std::result::Result<Footage, String> {
        let session = Session::start()?;
        let reader = attributes().and_then(|attributes| {
            // SAFETY: a NUL-terminated path and attributes of ours.
            unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(path), &attributes) }
        });
        let reader =
            reader.map_err(|e| format!("not a video Windows can play: {}", e.message()))?;
        Footage::new(session, reader, longest, false)
            .map_err(|e| format!("no video Windows can play in it: {}", e.message()))
    }

    fn new(
        session: Session,
        reader: IMFSourceReader,
        longest: u32,
        webcam: bool,
    ) -> Result<Footage> {
        // SAFETY: plain setters: the sound and any other stream are not read.
        unsafe {
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
        }
        if webcam {
            choose_native(&reader, longest)?;
        }
        set_output(&reader, longest)?;
        let shape = Shape::of(&reader)?;
        Ok(Footage {
            reader,
            shape,
            _session: session,
        })
    }

    pub fn read(&mut self) -> std::result::Result<Option<(Duration, Picture)>, String> {
        loop {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            // SAFETY: a blocking read into values of ours.
            unsafe {
                self.reader.ReadSample(
                    VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )
            }
            .map_err(|e| webcam_error(&e))?;
            let has = |flag: i32| flags & flag as u32 != 0;
            if has(MF_SOURCE_READERF_ERROR.0) {
                return Err("the video broke off".into());
            }
            if has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0) {
                self.shape = Shape::of(&self.reader).map_err(|e| e.message())?;
            }
            if let Some(sample) = sample {
                let bytes = bytes(&sample).map_err(|e| e.message())?;
                let picture = self.shape.cut(&bytes).ok_or("a picture of another size")?;
                let time = Duration::from_nanos(time.unsigned_abs() * 100);
                return Ok(Some((time, picture)));
            }
            if has(MF_SOURCE_READERF_ENDOFSTREAM.0) {
                return Ok(None);
            }
        }
    }

    pub fn rewind(&mut self) -> std::result::Result<(), String> {
        // SAFETY: position 0 in the reader's own time format (100 ns, a 64-bit number).
        unsafe {
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64))
        }
        .map_err(|e| e.message())
    }
}

fn webcam_error(error: &Error) -> String {
    if error.code() == ACCESS_DENIED {
        return "Windows does not let desktop programs use the camera (Settings, Privacy, Camera)"
            .into();
    }
    error.message()
}

/// The bytes of a sample, row after row without padding.
fn bytes(sample: &IMFSample) -> Result<Vec<u8>> {
    // SAFETY: the buffer is copied out while it is locked, or by its own copy into a vector of the length it names.
    unsafe {
        let buffer: IMFMediaBuffer = sample.ConvertToContiguousBuffer()?;
        if let Ok(rows) = buffer.cast::<IMF2DBuffer>() {
            let mut bytes = vec![0; rows.GetContiguousLength()? as usize];
            rows.ContiguousCopyTo(&mut bytes)?;
            return Ok(bytes);
        }
        let (mut at, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut at, None, Some(&mut length))?;
        let bytes = std::slice::from_raw_parts(at, length as usize).to_vec();
        buffer.Unlock()?;
        Ok(bytes)
    }
}
