// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzarix-camera/1`: the messages between the device's cameras and this computer, little-endian numbers of 32 bits. The
//! other end is `rom/packages/luzarix-camera/src/link.h`.

use std::io::{self, Write};

use luz_platform::pictures::Picture;

/// The back camera is 0, the front one 1.
pub const CAMERAS: usize = 2;
pub const PROTOCOL: u32 = 1;
/// Bytes of a message of the device.
pub const MESSAGE: usize = 8;

/// `LCAM`
const MAGIC: u32 = 0x4d41_434c;

/// What the device tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The version it speaks.
    Hello(u32),
    Opened(usize),
    Closed(usize),
    /// The last picture was taken; the next one is welcome.
    Next(usize),
}

impl Told {
    /// `None`: nothing this version knows.
    pub fn read(message: [u8; MESSAGE]) -> Option<Told> {
        let [a, b, c, d, value @ ..] = message;
        let value = u32::from_le_bytes(value);
        let camera = usize::try_from(value).ok().filter(|&at| at < CAMERAS);
        match u32::from_le_bytes([a, b, c, d]) {
            1 => Some(Told::Hello(value)),
            2 => camera.map(Told::Opened),
            3 => camera.map(Told::Closed),
            4 => camera.map(Told::Next),
            _ => None,
        }
    }
}

/// Sends `picture` for `camera`; `None` leaves the camera to the device's own test picture.
pub fn send(to: &mut impl Write, camera: usize, picture: Option<&Picture>) -> io::Result<()> {
    let (width, height) = picture.map_or((0, 0), |picture| (picture.width(), picture.height()));
    let mut header = Vec::with_capacity(16);
    for number in [MAGIC, camera as u32, width as u32, height as u32] {
        header.extend(number.to_le_bytes());
    }
    to.write_all(&header)?;
    picture.map_or(Ok(()), |picture| to.write_all(picture.nv12()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_two_numbers() {
        let read = |told: u32, value: u32| {
            let mut message = [0; MESSAGE];
            message[..4].copy_from_slice(&told.to_le_bytes());
            message[4..].copy_from_slice(&value.to_le_bytes());
            Told::read(message)
        };
        assert_eq!(read(1, 7), Some(Told::Hello(7)));
        assert_eq!(read(2, 0), Some(Told::Opened(0)));
        assert_eq!(read(3, 1), Some(Told::Closed(1)));
        assert_eq!(read(4, 1), Some(Told::Next(1)));
        assert_eq!((read(2, 2), read(9, 0)), (None, None));
    }

    #[test]
    fn a_picture_follows_its_size() {
        let mut sent = Vec::new();
        send(&mut sent, 1, Some(&Picture::black(4, 2))).expect("a vector");
        assert_eq!(&sent[..16], b"LCAM\x01\0\0\0\x04\0\0\0\x02\0\0\0");
        assert_eq!(sent.len(), 16 + 12);
        sent.clear();
        send(&mut sent, 0, None).expect("a vector");
        assert_eq!(sent, b"LCAM\0\0\0\0\0\0\0\0\0\0\0\0");
    }
}
