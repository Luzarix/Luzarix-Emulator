// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! From an upright picture to what the camera's sensor would see.
//!
//! A sensor of 4:3 lies on its side in the phone: the back one is turned by 90 degrees and the front one by 270
//! (`android.sensor.orientation` of the image's two cameras). An app turns a picture back by the sensor's angle and by how
//! the phone is held, so the picture is turned the other way here and stands upright in the app however the device is
//! turned. The front camera's picture is not mirrored: a camera app does that itself in its preview.
//!
//! The camera HAL hands its pictures on as those of a camera: every byte from 0 to 255 is used (JFIF). Videos and the
//! readers of the computer use 16 to 235 for the brightness and 16 to 240 for the colour, so the numbers are stretched.

use luz_platform::pictures::Picture;

/// Quarter turns counter-clockwise from the upright picture to the sensor of `camera`, with Android's picture on the
/// panel turned by `turns` quarter turns.
fn quarters(camera: usize, turns: u8) -> usize {
    let turns = usize::from(turns % 4);
    match camera {
        0 => (5 - turns) % 4,
        _ => (3 + turns) % 4,
    }
}

/// The sensor's picture of `source`: all of it with black borders, or its middle without.
pub fn compose(source: &Picture, whole: bool, camera: usize, turns: u8) -> Picture {
    let quarters = quarters(camera, turns);
    let (across, down) = if quarters.is_multiple_of(2) {
        (4, 3)
    } else {
        (3, 4)
    };
    let (width, height) = (source.width(), source.height());
    let (by_height, by_width) = (height * across / down, width * down / across);
    let framed = if whole {
        // The smallest frame of the sensor's proportions around the picture.
        let mut frame = Picture::black(width.max(by_height), height.max(by_width));
        let place = (middle(frame.width(), width), middle(frame.height(), height));
        copy(source, (0, 0), &mut frame, place, (width, height));
        frame
    } else {
        let even = |side: usize| (side & !1).max(2);
        let size = (even(width.min(by_height)), even(height.min(by_width)));
        let mut frame = Picture::black(size.0, size.1);
        let place = (middle(width, size.0), middle(height, size.1));
        copy(source, place, &mut frame, (0, 0), size);
        frame
    };
    let mut sensor = turned(framed, quarters);
    stretch(&mut sensor);
    sensor
}

/// From the numbers of a video to those of a camera.
fn stretch(picture: &mut Picture) {
    let table = |middle: i32, zero: i32, steps: i32| -> [u8; 256] {
        std::array::from_fn(|at| {
            let far = (at as i32 - middle) * 255;
            let rounded = (far + far.signum() * steps / 2) / steps;
            (zero + rounded).clamp(0, 255) as u8
        })
    };
    let (luma, chroma) = picture.planes_mut();
    for (plane, table) in [(luma, table(16, 0, 219)), (chroma, table(128, 128, 224))] {
        for byte in plane {
            *byte = table[usize::from(*byte)];
        }
    }
}

/// Where `inner` begins in the middle of `outer`; even, as the colour has half the resolution.
fn middle(outer: usize, inner: usize) -> usize {
    ((outer - inner) / 2) & !1
}

/// Copies a part of `size` at `start` in `from` to `place` in `to`; all numbers are even and inside the pictures.
fn copy(
    from: &Picture,
    start: (usize, usize),
    to: &mut Picture,
    place: (usize, usize),
    size: (usize, usize),
) {
    let (from_width, to_width) = (from.width(), to.width());
    let (luma, chroma) = from.planes();
    let (to_luma, to_chroma) = to.planes_mut();
    for (from, to, half) in [(luma, to_luma, 1), (chroma, to_chroma, 2)] {
        let rows = from.chunks_exact(from_width).skip(start.1 / half);
        let places = to.chunks_exact_mut(to_width).skip(place.1 / half);
        for (row, to_row) in rows.zip(places).take(size.1 / half) {
            to_row[place.0..place.0 + size.0].copy_from_slice(&row[start.0..start.0 + size.0]);
        }
    }
}

/// `picture` turned counter-clockwise.
fn turned(picture: Picture, quarters: usize) -> Picture {
    let (width, height) = (picture.width(), picture.height());
    let mut result = match quarters {
        0 => return picture,
        2 => Picture::black(width, height),
        _ => Picture::black(height, width),
    };
    let (luma, chroma) = picture.planes();
    let (to_luma, to_chroma) = result.planes_mut();
    turn::<1>(luma, width, quarters, to_luma);
    turn::<2>(chroma, width / 2, quarters, to_chroma);
    result
}

/// Turns a plane of `width` pixels a row, `N` bytes a pixel.
fn turn<const N: usize>(from: &[u8], width: usize, quarters: usize, to: &mut [u8]) {
    let (from, _) = from.as_chunks::<N>();
    let (to, _) = to.as_chunks_mut::<N>();
    let height = from.len() / width;
    if quarters == 2 {
        for (pixel, to) in from.iter().rev().zip(to) {
            *to = *pixel;
        }
        return;
    }
    for (y, row) in to.chunks_exact_mut(height).enumerate() {
        for (x, to) in row.iter_mut().enumerate() {
            *to = if quarters == 1 {
                from[x * width + width - 1 - y]
            } else {
                from[(height - 1 - x) * width + y]
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbered pixels: 8 × 6, the brightness counts on, every colour pair is its own number.
    fn numbered() -> Picture {
        let colours = (0..12u8).flat_map(|at| [at, 100 + at]);
        let nv12 = (0..48u8).chain(colours).collect();
        Picture::new(8, 6, nv12).expect("a picture")
    }

    #[test]
    fn a_turned_plane_keeps_every_pixel() {
        let left = turned(numbered(), 1);
        assert_eq!((left.width(), left.height()), (6, 8));
        // The upper right corner comes to the upper left.
        assert_eq!(left.planes().0[..6], [7, 15, 23, 31, 39, 47]);
        assert_eq!(left.planes().1[..6], [3, 103, 7, 107, 11, 111]);
        let right = turned(numbered(), 3);
        assert_eq!(right.planes().0[..6], [40, 32, 24, 16, 8, 0]);
        assert_eq!(right.planes().1[..6], [8, 108, 4, 104, 0, 100]);
        assert_eq!(turned(turned(numbered(), 1), 3), numbered());
        assert_eq!(turned(turned(numbered(), 2), 2), numbered());
        assert_eq!(turned(numbered(), 2), turned(turned(numbered(), 1), 1));
    }

    #[test]
    fn a_phone_held_upright_has_its_sensors_on_their_sides() {
        assert_eq!([0, 1, 2, 3].map(|turns| quarters(0, turns)), [1, 0, 3, 2]);
        assert_eq!([0, 1, 2, 3].map(|turns| quarters(1, turns)), [3, 0, 1, 2]);
    }

    #[test]
    fn a_camera_uses_every_number() {
        let nv12 = [0, 16, 126, 235, 255, 16, 16, 16, 16, 240, 128, 72].to_vec();
        let mut picture = Picture::new(4, 2, nv12).expect("a picture");
        stretch(&mut picture);
        assert_eq!(picture.planes().0, [0, 0, 128, 255, 255, 0, 0, 0]);
        assert_eq!(picture.planes().1, [0, 255, 128, 64]);
    }

    #[test]
    fn the_middle_or_all_of_a_picture_is_seen() {
        let wide = Picture::black(1280, 720);
        let size = |picture: &Picture| (picture.width(), picture.height());
        // Held upright the sensor sees 3:4 of it, on its side.
        assert_eq!(size(&compose(&wide, false, 0, 0)), (720, 540));
        assert_eq!(size(&compose(&wide, false, 0, 1)), (960, 720));
        assert_eq!(size(&compose(&wide, true, 1, 0)), (1706, 1280));
        assert_eq!(size(&compose(&wide, true, 1, 1)), (1280, 960));
        let mut white = Picture::black(8, 6);
        white.planes_mut().0.fill(235);
        let framed = compose(&white, true, 0, 0);
        assert_eq!(size(&framed), (10, 8));
        let bright = framed.planes().0.iter().filter(|&&y| y == 255).count();
        assert_eq!(bright, 48, "no pixel is lost");
        assert_eq!(
            size(&compose(&Picture::black(2, 1280), false, 0, 1)),
            (2, 2)
        );
    }
}
