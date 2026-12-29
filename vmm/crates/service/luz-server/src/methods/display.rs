// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether the board can have the display a configuration asks for (ADR 0042).

use luz_api::protocol::ErrorKind;
use luz_config::config::DeviceConfig;

use crate::service::{Failure, fail};

const RATES: [u16; 4] = [30, 60, 90, 120];
/// The display tells the guest its rate as a pixel clock of 16 bits, in steps of 10 kHz (EDID), for lines and columns
/// with these margins around the picture (crosvm `edid.rs`).
const MARGIN_WIDTH: u32 = 560;
const MARGIN_HEIGHT: u32 = 50;
const FASTEST_CLOCK: u32 = u16::MAX as u32;

/// Refuses a rate the board does not have, or one that is too high for the size of the display.
pub(super) fn check(config: &DeviceConfig) -> Result<(), Failure> {
    let display = config.display.as_ref();
    let given = config.profile.defaults();
    let width = display.and_then(|d| d.width).unwrap_or(given.width);
    let height = display.and_then(|d| d.height).unwrap_or(given.height);
    let rate = display
        .and_then(|d| d.refresh_hz)
        .unwrap_or(given.refresh_hz);
    let refused = |message: String| {
        Err(fail(ErrorKind::InvalidParams, message).with_detail("config.display.refresh_hz"))
    };
    if !RATES.contains(&rate) {
        return refused(format!("a display has 30, 60, 90 or 120 Hz, not {rate} Hz"));
    }
    let most = most_hz(width, height);
    if u32::from(rate) > 60 && u32::from(rate) > most {
        return refused(format!(
            "a display of {width}x{height} can have at most {most} Hz, not {rate} Hz"
        ));
    }
    Ok(())
}

fn most_hz(width: u32, height: u32) -> u32 {
    let points = u64::from(width + MARGIN_WIDTH) * u64::from(height + MARGIN_HEIGHT);
    u32::try_from(u64::from(FASTEST_CLOCK) * 10_000 / points).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(display: &str) -> Option<String> {
        let text = format!(
            r#"{{"luz_config":"1.4","profile":"performance","image":{{"id":"a"}},"display":{display}}}"#
        );
        let config = serde_json::from_str(&text).unwrap();
        check(&config).err().map(|failure| failure.message)
    }

    #[test]
    fn a_rate_the_display_cannot_have_is_refused() {
        assert_eq!(refusal("{}"), None, "the profile's own");
        assert_eq!(refusal(r#"{"refresh_hz":30}"#), None);
        let odd = refusal(r#"{"refresh_hz":75}"#).unwrap();
        assert!(odd.ends_with("not 75 Hz"), "{odd}");
        let large = r#"{"width":2160,"height":3840,"refresh_hz":"#;
        assert_eq!(refusal(&format!("{large}60}}")), None);
        let fast = refusal(&format!("{large}120}}")).unwrap();
        assert!(fast.contains("2160x3840 can have at most 6"), "{fast}");
    }
}
