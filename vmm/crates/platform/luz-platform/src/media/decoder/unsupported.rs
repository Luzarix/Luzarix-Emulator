// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Hosts without a decoder of ours: they offer no format.

use super::{Codec, Picture};

const NONE: &str = "videos are decoded by the host on Windows only";

pub(super) fn hardware_codecs() -> Result<Vec<Codec>, String> {
    Ok(Vec::new())
}

pub(super) struct Decoder;

impl Decoder {
    pub(super) fn open(_: Codec, _: u32, _: u32) -> Result<Decoder, String> {
        Err(NONE.into())
    }

    pub(super) fn decode(
        &mut self,
        _: &[u8],
        _: i64,
        _: &mut dyn FnMut(Picture),
    ) -> Result<(), String> {
        Err(NONE.into())
    }

    pub(super) fn drain(&mut self, _: &mut dyn FnMut(Picture)) -> Result<(), String> {
        Err(NONE.into())
    }

    pub(super) fn flush(&mut self) -> Result<(), String> {
        Err(NONE.into())
    }

    pub(super) fn reuse(&mut self, _: Vec<u8>) {}
}
