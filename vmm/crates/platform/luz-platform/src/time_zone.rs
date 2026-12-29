// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host's time zone, which the standard library does not tell: a device that goes online as the host does has the
//! same one, its first place follows the offset, and its light sensor the local hour.

/// Seconds the host's local time is ahead of UTC right now, daylight saving included; 0 when unknown.
pub fn utc_offset_seconds() -> i32 {
    sys::utc_offset_seconds()
}

/// The IANA name of the host's time zone (`Europe/Berlin`).
pub fn name() -> Option<String> {
    sys::name()
}

/// Whether `zone` is the IANA name of a time zone the host knows; Android takes an unknown one for GMT without a word.
pub fn is_known(zone: &str) -> bool {
    sys::is_known(zone)
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Globalization::{ucal_getCanonicalTimeZoneID, ucal_getDefaultTimeZone};
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

    /// No name is longer.
    const NAME: usize = 128;

    pub(super) fn name() -> Option<String> {
        let mut name = [0u16; NAME];
        let mut status = 0;
        // SAFETY: `name` has the length that is told; ICU writes there and into `status`.
        let length =
            unsafe { ucal_getDefaultTimeZone(name.as_mut_ptr(), NAME as i32, &mut status) };
        let name = name.get(..usize::try_from(length).ok()?)?;
        let name = String::from_utf16(name).ok()?;
        // ICU says so when Windows names a zone it does not know.
        (status <= 0 && name.contains('/') && name != "Etc/Unknown").then_some(name)
    }

    pub(super) fn is_known(zone: &str) -> bool {
        let zone: Vec<u16> = zone.encode_utf16().collect();
        let Ok(length) = i32::try_from(zone.len()) else {
            return false;
        };
        let mut canonical = [0u16; NAME];
        let (mut is_system, mut status) = (0, 0);
        // SAFETY: both texts have the lengths that are told; ICU writes into the last three.
        unsafe {
            ucal_getCanonicalTimeZoneID(
                zone.as_ptr(),
                length,
                canonical.as_mut_ptr(),
                NAME as i32,
                &mut is_system,
                &mut status,
            )
        };
        status <= 0 && is_system != 0
    }

    const STANDARD: u32 = 1;
    const DAYLIGHT: u32 = 2;
    const INVALID: u32 = u32::MAX;

    pub(super) fn utc_offset_seconds() -> i32 {
        let mut zone = TIME_ZONE_INFORMATION::default();
        // SAFETY: `zone` is a writable TIME_ZONE_INFORMATION; the call only fills it.
        let state = unsafe { GetTimeZoneInformation(&mut zone) };
        offset(state, &zone)
    }

    /// Windows states the bias the other way round: minutes to add to local time to get UTC.
    fn offset(state: u32, zone: &TIME_ZONE_INFORMATION) -> i32 {
        let season = match state {
            INVALID => return 0,
            STANDARD => zone.StandardBias,
            DAYLIGHT => zone.DaylightBias,
            _ => 0,
        };
        -(zone.Bias + season) * 60
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_bias_becomes_seconds_ahead_of_utc() {
            let zone = TIME_ZONE_INFORMATION {
                Bias: -60,
                StandardBias: 0,
                DaylightBias: -60,
                ..Default::default()
            };
            assert_eq!(offset(STANDARD, &zone), 3600);
            assert_eq!(offset(DAYLIGHT, &zone), 7200);
            assert_eq!(offset(0, &zone), 3600);
            assert_eq!(offset(INVALID, &zone), 0);
        }

        #[test]
        fn zones_have_the_names_android_knows() {
            for zone in [
                "Europe/Berlin",
                "Europe/Kyiv",
                "America/Argentina/Buenos_Aires",
            ] {
                assert!(is_known(zone), "{zone}");
            }
            for zone in ["", "Europe/Nowhere", "GMT+25:00", "W. Europe Standard Time"] {
                assert!(!is_known(zone), "{zone}");
            }
            assert!(name().is_none_or(|own| is_known(&own)));
        }

        #[test]
        fn the_host_offset_is_a_real_one() {
            let seconds = utc_offset_seconds();
            assert!((-12 * 3600..=14 * 3600).contains(&seconds), "{seconds}");
            assert_eq!(seconds % 900, 0);
        }
    }
}

/// macOS: not read yet, every device starts as in UTC.
#[cfg(not(windows))]
mod sys {
    pub(super) fn name() -> Option<String> {
        None
    }

    /// By its form alone.
    pub(super) fn is_known(zone: &str) -> bool {
        zone == "UTC" || zone.contains('/')
    }

    pub(super) fn utc_offset_seconds() -> i32 {
        0
    }
}
