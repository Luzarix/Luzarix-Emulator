// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn computer(memory_gib: u64, processors: u32, video_mib: Option<u64>) -> Computer {
    Computer {
        memory_mib: memory_gib * 1024,
        processors,
        performance_processors: None,
        video_mib,
        disk_free_mib: Some(1 << 20),
    }
}

fn of(computer: &Computer, profile: Profile) -> (u8, u32, u32, Bound) {
    let limits = computer.limits(None);
    let found = limits.profiles.iter().find(|l| l.profile == profile);
    let found = found.expect("profile");
    (
        found.cpus,
        found.memory_mib,
        found.fits_at_once,
        found.bound_by,
    )
}

#[test]
fn a_weak_computer_gets_smaller_devices_and_fits_one() {
    let weak = computer(6, 3, None);
    assert_eq!(of(&weak, Profile::Testing), (2, 2048, 1, Bound::Memory));
    assert_eq!(of(&weak, Profile::Minimal), (2, 2048, 1, Bound::Memory));
}

#[test]
fn a_big_computer_keeps_the_profiles_sizes() {
    let big = computer(32, 16, Some(6144));
    assert_eq!(of(&big, Profile::Testing), (4, 4096, 6, Bound::Memory));
    assert_eq!(of(&big, Profile::Automation), (2, 2048, 11, Bound::Memory));
}

#[test]
fn the_processor_the_video_memory_and_the_disk_bound_too() {
    let drawn = computer(64, 8, None);
    assert_eq!(of(&drawn, Profile::Automation).2, 5);
    assert_eq!(of(&drawn, Profile::Automation).3, Bound::Processor);
    let small_card = computer(64, 32, Some(2048));
    assert_eq!(of(&small_card, Profile::Automation).2, 4);
    assert_eq!(
        of(&small_card, Profile::Automation).3,
        Bound::GraphicsMemory
    );
    let full_disk = Computer {
        disk_free_mib: Some(20_000),
        ..computer(64, 32, Some(8192))
    };
    assert_eq!(of(&full_disk, Profile::Automation).3, Bound::Disk);
}

#[test]
fn only_what_is_left_out_is_written_into_a_created_device() {
    let config = |more: &str| -> DeviceConfig {
        let text =
            format!(r#"{{"luz_config":"1.4","profile":"testing","image":{{"id":"a"}}{more}}}"#);
        serde_json::from_str(&text).expect("config")
    };
    let mut plain = config("");
    size_left_out(&mut plain, &computer(32, 16, None));
    assert_eq!(plain, config(""));
    size_left_out(&mut plain, &computer(8, 4, None));
    assert_eq!(plain.cpu.as_ref().and_then(|c| c.count), Some(2));
    assert_eq!(plain.memory.as_ref().and_then(|m| m.size_mib), Some(2048));
    let mut own = config(r#","cpu":{"count":4},"memory":{"size_mib":4096}"#);
    let asked = own.clone();
    size_left_out(&mut own, &computer(8, 4, None));
    assert_eq!(own, asked);
}

#[test]
fn the_notice_comes_with_the_first_device_too_many() {
    let weak = computer(8, 8, None);
    assert_eq!(weak.over(&[8192]), None, "one alone is never too many");
    assert_eq!(weak.over(&[2048, 2048]), None);
    assert_eq!(weak.over(&[2048, 2048, 2048]), Some(Bound::Memory));
    assert_eq!(
        computer(64, 4, None).over(&[2048; 3]),
        Some(Bound::Processor)
    );
}
