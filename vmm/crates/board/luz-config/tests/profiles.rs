// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Profile defaults stay inside `lvb/1` and match the table in `docs/board.md`.

use luz_config::config::GpuMode;
use luz_config::profile::Profile;

const PROFILES: [Profile; 4] = Profile::ALL;

#[test]
fn minimal_fits_the_weak_pc() {
    let defaults = Profile::Minimal.defaults();
    assert_eq!((defaults.cpu_count, defaults.memory_mib), (2, 2048));
    assert_eq!(
        (defaults.width, defaults.height, defaults.refresh_hz),
        (720, 1280, 30)
    );
    assert_eq!(defaults.gpu, GpuMode::Auto);
    assert!(defaults.cpu_limit <= 2);
    assert!(!defaults.devices.sound && !defaults.devices.wifi);
    assert!(
        defaults.devices.balloon,
        "a weak PC needs its memory back most"
    );
}

#[test]
fn defaults_stay_inside_lvb() {
    for profile in PROFILES {
        let d = profile.defaults();
        assert!(
            (1..=8).contains(&d.cpu_count) && d.cpu_count <= d.cpu_limit,
            "{profile:?}"
        );
        assert!(
            d.memory_mib >= 1024 && d.memory_mib % 256 == 0,
            "{profile:?}"
        );
        assert!(d.width % 2 == 0 && d.height % 2 == 0, "{profile:?}");
        assert!([30, 60, 90, 120].contains(&d.refresh_hz), "{profile:?}");
        assert!((120..=640).contains(&d.dpi), "{profile:?}");
    }
}

#[test]
fn every_profile_picks_graphics_automatically_and_only_performance_has_a_gamepad() {
    for profile in PROFILES {
        let d = profile.defaults();
        assert_eq!(d.gpu, GpuMode::Auto, "{profile:?}");
        assert_eq!(
            d.devices.gamepad,
            profile == Profile::Performance,
            "{profile:?}"
        );
    }
}

#[test]
fn android_decodes_videos_unless_the_user_says_otherwise() {
    for profile in PROFILES {
        assert!(!profile.defaults().devices.video_decoding, "{profile:?}");
    }
}

#[test]
fn the_graphics_values_before_1_3_are_still_read() {
    let mode = |text: &str| serde_json::from_str::<GpuMode>(text).expect(text);
    assert_eq!(mode("\"2d\""), GpuMode::GuestCpu);
    assert_eq!(mode("\"gfxstream\""), GpuMode::Gpu);
    assert_eq!(mode("\"host-cpu\""), GpuMode::HostCpu);
    assert_eq!(
        serde_json::to_string(&GpuMode::GuestCpu).ok().as_deref(),
        Some("\"guest-cpu\"")
    );
}
