// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A still picture: any format Windows has a decoder for (JPEG, PNG, BMP, GIF, TIFF, WebP, HEIF with its extension).

use std::path::Path;

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPRGBA, IWICBitmapFrameDecode,
    IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICBitmapTransformOptions, WICBitmapTransformRotate0,
    WICBitmapTransformRotate90, WICBitmapTransformRotate180, WICBitmapTransformRotate270,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{HSTRING, Interface, PCWSTR, w};

use super::super::{Picture, within};
use crate::com::Com;
use crate::media::rgbx_to_nv12;

/// Where a JPEG and a TIFF (also a HEIF) keep how the camera was held.
const ORIENTATIONS: [PCWSTR; 2] = [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")];

pub fn still(path: &Path, longest: u32) -> Result<Picture, String> {
    let _com = Com::start()?;
    decode(path, longest)
        .map_err(|e| e.message())?
        .ok_or_else(|| "the picture is empty".into())
}

fn decode(path: &Path, longest: u32) -> windows::core::Result<Option<Picture>> {
    // SAFETY: COM calls on objects this function owns; COM runs on this thread for as long as it does.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let turn = orientation(&frame);
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        // Scaled first: turning a large picture costs more than turning a small one.
        let (width, height) = within(width, height, longest);
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        // Colours multiplied by their opacity: what is transparent becomes black.
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let source: IWICBitmapSource = if turn == WICBitmapTransformRotate0 {
            converter.cast()?
        } else {
            let rotator = factory.CreateBitmapFlipRotator()?;
            rotator.Initialize(&converter, turn)?;
            rotator.cast()?
        };
        let (mut width, mut height) = (0, 0);
        source.GetSize(&mut width, &mut height)?;
        let (width, height) = (width as usize, height as usize);
        let mut pixels = vec![0u8; width * height * 4];
        source.CopyPixels(std::ptr::null(), (width * 4) as u32, &mut pixels)?;
        let nv12 = rgbx_to_nv12(&pixels, width, height, width * 4);
        Ok(Picture::new(width, height, nv12))
    }
}

/// How the picture is to be turned to stand upright (EXIF 274). Mirrored ones, which no camera writes, stay as they are.
fn orientation(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    // SAFETY: the query fills a value this function owns; a picture without the entry refuses.
    let held = unsafe {
        frame.GetMetadataQueryReader().ok().and_then(|reader| {
            ORIENTATIONS.iter().find_map(|query| {
                let mut value = PROPVARIANT::default();
                reader.GetMetadataByName(*query, &mut value).ok()?;
                u16::try_from(&value).ok()
            })
        })
    };
    match held {
        Some(3) => WICBitmapTransformRotate180,
        Some(6) => WICBitmapTransformRotate90,
        Some(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}
