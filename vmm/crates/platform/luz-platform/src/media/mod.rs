// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Video of the host. Encoding: the screen of a device as H.264, HEVC or AV1 for a stream. Decoding: the videos of its apps
//! (`decoder`). Windows: Media Foundation.

#[cfg(windows)]
mod async_mft;
mod av1;
mod codec;
pub mod decoder;
#[cfg(windows)]
pub mod encoder;
#[cfg(windows)]
pub mod encoders;
mod h264;
mod hevc;
#[cfg(windows)]
pub(crate) mod mft;
#[cfg(windows)]
pub mod nv12;
#[cfg(windows)]
pub(crate) mod samples;
#[cfg(windows)]
pub(crate) mod session;
#[cfg(windows)]
pub mod textures;
// Fed by the encoder, which runs on Windows only for now.
#[cfg_attr(not(windows), allow(dead_code))]
mod units;

pub use codec::Codec;
pub use units::Unit;

/// RGBX (the frame ring's pixels, bytes R, G, B, X; `stride` bytes a row) → NV12 (a Y plane, then interleaved U and V at half
/// resolution), BT.601 limited range as video encoders expect. `width` and `height` are even.
pub fn rgbx_to_nv12(rgbx: &[u8], width: usize, height: usize, stride: usize) -> Vec<u8> {
    let mut out = vec![0u8; width * height * 3 / 2];
    let (luma, chroma) = out.split_at_mut(width * height);
    for y in 0..height {
        let row = &rgbx[y * stride..y * stride + width * 4];
        for x in 0..width {
            let (r, g, b) = (
                i32::from(row[x * 4]),
                i32::from(row[x * 4 + 1]),
                i32::from(row[x * 4 + 2]),
            );
            luma[y * width + x] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
        }
    }
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let at = y * stride + x * 4;
            let (r, g, b) = (
                i32::from(rgbx[at]),
                i32::from(rgbx[at + 1]),
                i32::from(rgbx[at + 2]),
            );
            let index = (y / 2) * width + x;
            chroma[index] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
            chroma[index + 1] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_and_black_convert_to_studio_range() {
        let white = rgbx_to_nv12(&[255; 4 * 4], 2, 2, 8);
        assert_eq!(&white[..4], &[235; 4]);
        assert_eq!(&white[4..], &[128, 128]);
        let black = rgbx_to_nv12(&[0; 4 * 4], 2, 2, 8);
        assert_eq!(&black[..4], &[16; 4]);
        let red = rgbx_to_nv12(&[255, 0, 0, 0].repeat(4), 2, 2, 8);
        assert_eq!(
            (red[0], red[4], red[5]),
            (82, 90, 240),
            "BT.601 red: Y 82, U 90, V 240"
        );
    }

    /// H.264 with whatever encoder this computer has.
    #[cfg(windows)]
    fn encoder() -> Result<encoder::Encoder, String> {
        let settings = encoder::Settings {
            codec: Codec::H264,
            width: 320,
            height: 240,
            fps: 30,
            bitrate: 1_000_000,
            gop: 30,
        };
        encoder::Encoder::open(&settings, encoder::Which::Any, None)
    }

    /// A stream that starts anew opens an encoder right after closing one; hardware ones are limited in number.
    #[cfg(windows)]
    #[test]
    fn encoders_open_and_close_one_after_another() {
        let mut hardware = Vec::new();
        for _ in 0..5 {
            let Ok(mut encoder) = encoder() else {
                return;
            };
            encoder
                .encode(&vec![90; 320 * 240 * 3 / 2], 0, true)
                .unwrap();
            hardware.push(encoder.hardware);
        }
        assert!(hardware.iter().all(|&h| h == hardware[0]), "{hardware:?}");
    }

    /// A real encode where Media Foundation is there (Windows client editions; servers may lack it).
    #[cfg(windows)]
    #[test]
    fn frames_become_annex_b_with_parameter_sets() {
        let Ok(mut encoder) = encoder() else {
            return;
        };
        let mut units = Vec::new();
        for i in 0..10u8 {
            let frame = rgbx_to_nv12(&vec![i.wrapping_mul(20); 320 * 240 * 4], 320, 240, 320 * 4);
            units.extend(encoder.encode(&frame, u64::from(i), i == 0).unwrap());
        }
        assert!(
            units
                .first()
                .is_some_and(|unit| Codec::H264.is_key(&unit.data))
        );
    }
}
