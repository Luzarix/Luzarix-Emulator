// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Decoded pictures out of the graphics card's memory.

use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Media::MediaFoundation::{
    IMFDXGIBuffer, IMFMediaType, IMFSample, MF_MT_FRAME_SIZE, MF_MT_MINIMUM_DISPLAY_APERTURE,
    MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX,
    MFVideoArea,
};
use windows::core::{GUID, Interface};

use super::Colour;
use crate::media::mft::error;

/// Windows' numbers (`MFVideoPrimaries` and its like) as Android's (`C2Color`); what is missing here is not told.
const PRIMARIES: [u8; 10] = [0, 0, 1, 2, 3, 4, 4, 0, 4, 6];
const TRANSFERS: [u8; 17] = [0, 1, 0, 0, 4, 3, 0, 2, 5, 0, 0, 3, 3, 3, 0, 6, 7];
const MATRICES: [u8; 6] = [0, 1, 3, 4, 5, 5];

/// The part of the decoder's textures that is the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Layout {
    pub(super) left: u32,
    pub(super) top: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) colour: Colour,
}

impl Layout {
    pub(super) fn of(kind: &IMFMediaType) -> Result<Layout, String> {
        // SAFETY: getters on a live media type; the blob goes into a plain struct of exactly its size.
        let (size, area) = unsafe {
            let size = kind
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map_err(|e| error("size of the pictures", e))?;
            let mut area = MFVideoArea::default();
            let bytes = std::slice::from_raw_parts_mut(
                std::ptr::from_mut(&mut area).cast::<u8>(),
                size_of::<MFVideoArea>(),
            );
            let known = kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None);
            (size, known.is_ok().then_some(area))
        };
        let coded = ((size >> 32) as u32, size as u32);
        let shown = area.map(|area| {
            let start = (area.OffsetX.value, area.OffsetY.value);
            let side = |length: i32| length.max(0).cast_unsigned();
            let at = |offset: i16| u32::from(offset.max(0).cast_unsigned());
            [
                at(start.0),
                at(start.1),
                side(area.Area.cx),
                side(area.Area.cy),
            ]
        });
        let layout = Layout::cut(coded, shown, colour(kind));
        layout.ok_or_else(|| format!("pictures of {}x{} are not decoded", coded.0, coded.1))
    }

    /// `shown` is left, top, width and height within pictures of the size `coded`. Everything is made even, as chroma
    /// has half the rows and columns.
    fn cut(coded: (u32, u32), shown: Option<[u32; 4]>, colour: Colour) -> Option<Layout> {
        let whole = [0, 0, coded.0, coded.1];
        let inside = |[left, top, width, height]: &[u32; 4]| {
            *width > 0 && *height > 0 && left + width <= coded.0 && top + height <= coded.1
        };
        let [left, top, width, height] =
            shown.filter(inside).unwrap_or(whole).map(|side| side & !1);
        (super::check_size(width, height).is_ok()).then_some(Layout {
            left,
            top,
            width,
            height,
            colour,
        })
    }

    fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 3 / 2
    }
}

fn colour(kind: &IMFMediaType) -> Colour {
    let code = |key: &GUID, table: &[u8]| {
        // SAFETY: a getter on a live media type.
        let value = unsafe { kind.GetUINT32(key) }.unwrap_or(0) as usize;
        table.get(value).copied().unwrap_or(0)
    };
    Colour {
        // 1 is every number from 0 to 255, 2 is 16 to 235, for both.
        range: code(&MF_MT_VIDEO_NOMINAL_RANGE, &[0, 1, 2]),
        primaries: code(&MF_MT_VIDEO_PRIMARIES, &PRIMARIES),
        transfer: code(&MF_MT_TRANSFER_FUNCTION, &TRANSFERS),
        matrix: code(&MF_MT_YUV_MATRIX, &MATRICES),
    }
}

/// Copies textures of one decoder into memory of the processor.
pub(super) struct Reader {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    staging: Option<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC)>,
}

impl Reader {
    pub(super) fn new(device: &ID3D11Device) -> Result<Reader, String> {
        // SAFETY: a getter on a live device.
        let context = unsafe { device.GetImmediateContext() }.map_err(|e| error("context", e))?;
        Ok(Reader {
            device: device.clone(),
            context,
            staging: None,
        })
    }

    /// The picture of `sample` as tight NV12 in `out`, whose memory is used again.
    pub(super) fn read(
        &mut self,
        sample: &IMFSample,
        layout: &Layout,
        mut out: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let (texture, slice) = texture_of(sample)?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: a getter into a local.
        unsafe { texture.GetDesc(&mut desc) };
        if layout.left + layout.width > desc.Width || layout.top + layout.height > desc.Height {
            return Err("the decoder's pictures are smaller than it says".into());
        }
        let staging = self.staging(desc)?;
        out.resize(layout.bytes(), 0);
        // SAFETY: both textures belong to our device and have one size and format. Map waits for the copy and gives
        // `desc.Height` rows of luma and half as many of chroma, `RowPitch` apart, read before Unmap.
        unsafe {
            self.context
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, slice, None);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| error("reading a picture", e))?;
            let pitch = mapped.RowPitch as usize;
            let rows = std::slice::from_raw_parts(
                mapped.pData.cast::<u8>(),
                pitch * desc.Height as usize * 3 / 2,
            );
            copy_nv12(rows, pitch, desc.Height as usize, layout, &mut out);
            self.context.Unmap(&staging, 0);
        }
        Ok(out)
    }

    /// The texture the processor may read, made again when the decoder changes the size of its own.
    fn staging(&mut self, of: D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D, String> {
        if let Some((staging, desc)) = &self.staging
            && (desc.Width, desc.Height, desc.Format) == (of.Width, of.Height, of.Format)
        {
            return Ok(staging.clone());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            ArraySize: 1,
            MipLevels: 1,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            MiscFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..of
        };
        let mut made = None;
        // SAFETY: a texture of our device; the descriptor and the out-parameter are locals.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut made)) }
            .map_err(|e| error("staging texture", e))?;
        let made = made.ok_or("staging texture: none")?;
        self.staging = Some((made.clone(), desc));
        Ok(made)
    }
}

/// The texture a decoder's sample holds, and which one of its array.
fn texture_of(sample: &IMFSample) -> Result<(ID3D11Texture2D, u32), String> {
    // SAFETY: getters on a live sample; `GetResource` writes one interface pointer we then own.
    unsafe {
        let buffer = sample
            .GetBufferByIndex(0)
            .map_err(|e| error("picture", e))?;
        let buffer: IMFDXGIBuffer = buffer
            .cast()
            .map_err(|_| "the graphics card does not decode this stream")?;
        let mut texture: Option<ID3D11Texture2D> = None;
        buffer
            .GetResource(
                &ID3D11Texture2D::IID,
                std::ptr::from_mut(&mut texture).cast(),
            )
            .map_err(|e| error("texture of a picture", e))?;
        let slice = buffer
            .GetSubresourceIndex()
            .map_err(|e| error("texture of a picture", e))?;
        Ok((texture.ok_or("texture of a picture: none")?, slice))
    }
}

/// Cuts the shown part out of NV12 rows `pitch` bytes apart; chroma starts after `height` rows.
fn copy_nv12(rows: &[u8], pitch: usize, height: usize, layout: &Layout, out: &mut [u8]) {
    let (left, width) = (layout.left as usize, layout.width as usize);
    let (top, luma) = (layout.top as usize, layout.height as usize);
    let shown = (top..top + luma).chain((0..luma / 2).map(|row| height + top / 2 + row));
    for (line, row) in out.chunks_exact_mut(width).zip(shown) {
        let at = row * pitch + left;
        line.copy_from_slice(&rows[at..at + width]);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_shown_part_is_cut_out_of_padded_rows() {
        // 6 x 4 coded, rows 8 apart; shown: 4 x 2 from (2, 2).
        let mut rows: Vec<u8> = (0..48).collect();
        rows.truncate(48);
        let layout = Layout::cut((6, 4), Some([2, 2, 4, 2]), Colour::default()).unwrap();
        let mut out = vec![0; layout.bytes()];
        copy_nv12(&rows, 8, 4, &layout, &mut out);
        assert_eq!(out, [18, 19, 20, 21, 26, 27, 28, 29, 42, 43, 44, 45]);
    }

    #[test]
    fn a_wrong_shown_part_is_the_whole_picture() {
        let whole = Layout::cut((1920, 1088), Some([0, 0, 1920, 1089]), Colour::default()).unwrap();
        assert_eq!((whole.width, whole.height), (1920, 1088));
        let shown = Layout::cut((1920, 1088), Some([0, 0, 1920, 1080]), Colour::default()).unwrap();
        assert_eq!((shown.width, shown.height), (1920, 1080));
        let odd = Layout::cut((322, 180), Some([0, 0, 321, 179]), Colour::default()).unwrap();
        assert_eq!((odd.width, odd.height), (320, 178));
        assert_eq!(Layout::cut((8192, 4320), None, Colour::default()), None);
        assert_eq!(Layout::cut((0, 0), None, Colour::default()), None);
    }
}
