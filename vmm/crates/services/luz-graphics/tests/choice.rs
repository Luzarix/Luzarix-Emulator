// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The cases of `tests/runtime/test_graphics_choice.py`: the pick, the drivers list, the fallback of `auto`, the
//! refusal of an explicit `gpu`, and the JSON shapes of LVMP 1.8 / lea/1 1.4.

mod common;

use common::*;
use luz_graphics::rules::{Rule, known_issue, shipped};
use luz_graphics::{Gpu, Mode, choose, driver_text, resolve, survey};
use serde_json::{json, to_value};

fn gpus(devices: &[luz_graphics::PhysicalDevice]) -> Vec<Gpu> {
    (0u32..)
        .zip(devices)
        .map(|(index, device)| Gpu::from_device(index, device))
        .collect()
}

#[test]
fn the_preferred_adapter_wins_over_the_discrete_order() {
    let all = gpus(&[
        card("Iris", INTEGRATED, Some(0x10)),
        card("GeForce", DISCRETE, Some(0x20)),
        card("SwiftShader", CPU, None),
    ]);
    assert_eq!(choose(&all, Some(0x20)), Some(1));
    assert_eq!(choose(&all, Some(0x10)), Some(0));
    assert_eq!(choose(&all, None), Some(1));
    assert_eq!(choose(&all[2..], None), None);
    let twins = gpus(&[geforce(), geforce()]);
    assert_eq!(choose(&twins, None), Some(0)); // of equals the first
}

#[test]
fn known_issues_come_from_the_list_and_the_vulkan_version() {
    let with = |change: fn(&mut Gpu)| {
        let mut one = gpu();
        change(&mut one);
        one
    };
    let rules = shipped();
    let dozen = known_issue(&with(|g| g.driver_id = 23), &rules).unwrap();
    assert!(dozen.starts_with("Vulkan on Direct3D 12"));
    let basic = with(|g| g.name = "MICROSOFT basic render driver".to_string());
    assert!(known_issue(&basic, &rules).is_some());
    let old = known_issue(&with(|g| g.api = 1 << 22), &rules).unwrap();
    assert_eq!(
        old,
        "Vulkan 1.0.0 is older than 1.1, which the GPU path needs"
    );
    assert_eq!(known_issue(&gpu(), &rules), None);
    let below = [Rule {
        vendor_id: Some(0x10DE),
        driver_below: Some("500.10".to_string()),
        issue: "old".to_string(),
        ..Rule::default()
    }];
    let old_driver = with(|g| g.driver = "472.12".to_string());
    assert_eq!(known_issue(&old_driver, &below).as_deref(), Some("old"));
    assert_eq!(known_issue(&gpu(), &below), None);
    assert_eq!(known_issue(&with(|g| g.vendor_id = 0x1002), &below), None);
    let empty = [Rule::default()];
    assert_eq!(known_issue(&gpu(), &empty), None);
}

#[test]
fn driver_versions_read_as_their_vendors_write_them() {
    assert_eq!(driver_text(0x10DE, (610 << 22) | (88 << 14), ""), "610.88");
    assert_eq!(driver_text(0x1002, 0, " 25.10.2 "), "25.10.2");
    assert_eq!(driver_text(0x1002, (2 << 22) | 341, "AMD"), "2.0.341");
}

#[test]
fn auto_renders_on_the_gpu_that_passed() {
    let folder = Folder::new();
    let mut host = FakeHost::of(vec![
        card("Iris", INTEGRATED, Some(1)),
        card("GeForce", DISCRETE, Some(2)),
    ]);
    host.preferred = Some(2);
    let drawing = resolve(&host, &folder.device(Mode::Auto)).unwrap();
    assert_eq!(
        (drawing.mode, drawing.fallback.as_deref()),
        (Mode::Gpu, None)
    );
    assert_eq!(drawing.reason, "GeForce (discrete)");
    assert_eq!(*host.runs.borrow(), [1]);
    let variable = ("ANDROID_EMU_VK_SELECT_GPU", "1".to_string());
    assert_eq!(drawing.environment(), Some(variable));
}

#[test]
fn auto_falls_back_with_a_notice_only_when_a_gpu_was_there() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let failed = FakeHost::failing(vec![geforce()], "vkCreateDevice failed");
    let drawing = resolve(&failed, &device).unwrap();
    let notice = Some("GeForce: vkCreateDevice failed".to_string());
    assert_eq!((drawing.mode, drawing.fallback), (Mode::GuestCpu, notice));

    let mut dozen = geforce();
    dozen.driver_id = 23;
    let listed = FakeHost::of(vec![dozen]);
    let drawing = resolve(&listed, &device).unwrap();
    let notice = drawing.fallback.unwrap();
    assert!(notice.starts_with("GeForce: Vulkan on Direct3D 12"));
    assert!(listed.runs.borrow().is_empty());

    let none = FakeHost::of(vec![card("SwiftShader", CPU, None)]);
    assert_eq!(
        to_value(resolve(&none, &device).unwrap()).unwrap(),
        json!({"requested": "auto", "mode": "guest-cpu", "reason": "no hardware GPU with Vulkan"})
    );
    let mut plain = folder.device(Mode::Auto);
    plain.backend = folder.0.join("missing.dll");
    let drawing = resolve(&none, &plain).unwrap();
    assert_eq!(drawing.reason, "the runtime has no gfxstream backend");
    assert_eq!((drawing.mode, drawing.fallback), (Mode::GuestCpu, None));
}

#[test]
fn an_explicit_gpu_never_falls_back() {
    let folder = Folder::new();
    let device = folder.device(Mode::Gpu);
    let failed = FakeHost::failing(vec![geforce()], "boom");
    assert_eq!(
        resolve(&failed, &device).unwrap_err().to_string(),
        "graphics `gpu`: GeForce: boom; choose Automatic or Processor"
    );
    assert_eq!(
        resolve(&FakeHost::of(Vec::new()), &device).unwrap_err().0,
        "graphics `gpu`: no hardware GPU with Vulkan"
    );
    let mut dozen = geforce();
    dozen.driver_id = 23; // the user overrides the list
    let drawing = resolve(&FakeHost::of(vec![dozen]), &device).unwrap();
    assert_eq!(
        (drawing.mode, drawing.reason.as_str()),
        (Mode::Gpu, "chosen")
    );
    let mut bare = folder.device(Mode::HostCpu);
    bare.backend = folder.0.join("missing.dll");
    let error = resolve(&FakeHost::of(Vec::new()), &bare).unwrap_err();
    assert_eq!(
        error.0,
        "graphics `host-cpu` needs the runtime's gfxstream backend"
    );
    for mode in [Mode::HostCpu, Mode::GuestCpu] {
        let drawing = resolve(&FakeHost::of(Vec::new()), &folder.device(mode)).unwrap();
        assert_eq!((drawing.mode, drawing.environment()), (mode, None));
    }
    assert_eq!(Mode::from_name("host-cpu"), Some(Mode::HostCpu));
    assert_eq!(Mode::from_name("vulkan"), None);
}

#[test]
fn the_check_answers_as_host_gpu() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let mut one = geforce();
    one.extensions = vec![
        "VK_KHR_external_memory_win32".to_string(),
        "VK_KHR_external_semaphore_win32".to_string(),
    ];
    let host = FakeHost::of(vec![one, card("SwiftShader", CPU, None)]);
    let found = survey(&host, &device.backend, &device.cache, false);
    assert_eq!(
        to_value(found).unwrap(),
        json!({
            "tier": "vulkan",
            "reason": "GeForce (discrete)",
            "gpus": [
                {"name": "GeForce", "kind": "discrete", "vendor_id": 4318, "device_id": 8580,
                 "driver": "610.88", "vulkan": "1.4.341", "texture_frames": true, "luid": "0x100"},
                {"name": "SwiftShader", "kind": "cpu", "vendor_id": 4318, "device_id": 8580,
                 "driver": "610.88", "vulkan": "1.4.341", "texture_frames": false}
            ],
            "chosen": 0,
            "probe": {"ok": true, "ms": 0, "cached": false},
            "memory": {"total_mb": 6144, "available_mb": 5000}
        })
    );
}

#[test]
fn auto_leaves_the_gpu_when_its_video_memory_is_used_up() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let mut host = FakeHost::of(vec![geforce()]);
    host.available_mb = 200;
    let drawing = resolve(&host, &device).unwrap();
    let notice = "GeForce: only 200 MB of video memory available";
    assert_eq!(drawing.fallback.as_deref(), Some(notice));
    let found = to_value(survey(&host, &device.backend, &device.cache, false)).unwrap();
    assert_eq!(
        found["memory"],
        json!({"total_mb": 6144, "available_mb": 200})
    );
    assert_eq!(found["tier"], "compat");
}
