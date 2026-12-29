// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device's display as clients see it: the panel, how Android turned the picture on it (ADR 0035), the frame ring.

use std::sync::atomic::Ordering;

use luz_control::protocol::types::display::{
    DisplayConfig, DisplayInfo, FrameProtocol, FrameRingInfo, Rotation,
};
use luz_control::protocol::{ErrorKind, ErrorObject, Event};

use crate::device::Device;

/// The board has one display.
pub fn check_index(index: u8) -> Result<(), ErrorObject> {
    match index {
        0 => Ok(()),
        _ => Err(ErrorObject::new(
            ErrorKind::NotFound,
            format!("no display {index}"),
        )),
    }
}

impl Device {
    /// The display as it is turned now.
    pub fn display(&self) -> DisplayInfo {
        self.display_turned(self.turns.load(Ordering::Relaxed))
    }

    /// The display with its picture turned by `turns` quarter turns.
    pub fn display_turned(&self, turns: u8) -> DisplayInfo {
        let spec = &self.spec;
        DisplayInfo {
            index: 0,
            width: spec.width,
            height: spec.height,
            dpi: u16::try_from(spec.dpi).unwrap_or(u16::MAX),
            refresh_hz: u16::try_from(spec.display_hz()).unwrap_or(u16::MAX),
            rotation: Rotation::of_panel(spec.width, spec.height, turns),
            turns: turns % 4,
        }
    }

    /// The display has its size, density and rate from the start (ADR 0042): asking for what it has is answered with it.
    pub fn configure_display(&self, wanted: &DisplayConfig) -> Result<DisplayInfo, ErrorObject> {
        check_index(wanted.index)?;
        let has = self.display();
        let same = wanted.width.is_none_or(|width| width == has.width)
            && wanted.height.is_none_or(|height| height == has.height)
            && wanted.dpi.is_none_or(|dpi| dpi == has.dpi)
            && wanted.refresh_hz.is_none_or(|rate| rate == has.refresh_hz);
        if same {
            return Ok(has);
        }
        let message = "the size, density and rate of a display change when the device starts again: \
                       set `display` in its configuration";
        Err(ErrorObject::new(ErrorKind::NotSupported, message))
    }

    /// Android turned the picture; clients hear of it when it is another turn than before.
    pub fn turned(&self, turns: u8) {
        let turns = turns % 4;
        if self.turns.swap(turns, Ordering::Relaxed) != turns {
            self.notifier.notify(Event::DisplayChanged(self.display()));
        }
    }

    /// The frame ring of a display (lvmp 1.3, ADR 0006): crosvm patch 0009 publishes its scanout there.
    pub fn frames(&self, index: u8) -> Result<FrameRingInfo, ErrorObject> {
        check_index(index)?;
        let spec = &self.spec;
        Ok(FrameRingInfo {
            index,
            protocol: FrameProtocol::Lfr1,
            name: format!("{}-{index}", spec.frame_ring()),
            width: spec.width,
            height: spec.height,
        })
    }
}
