// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn record(config: &str) -> DeviceRecord {
    DeviceRecord {
        id: "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35".into(),
        name: "Phone 1".into(),
        labels: Default::default(),
        creator: "luzctl".into(),
        created_at_ms: 0,
        config: serde_json::from_str(config).unwrap(),
        adb_port: 7100,
        prepared: false,
    }
}

#[test]
fn defaults_and_the_manager_s_window_settings() {
    let config = r#"{"luz_config":"1.1","profile":"testing","image":{"id":"img"},
        "display":{"keep_on":true},"wallpaper":"aurora"}"#;
    let spec = device_spec(
        &record(config),
        Path::new("/d"),
        Path::new("/img"),
        Path::new("/c"),
        "key",
    );
    assert_eq!(spec["crosvm"], "/c");
    let screen = [&spec["width"], &spec["height"], &spec["dpi"]];
    assert_eq!(screen, [1080, 1920, 420], "the profile's");
    assert_eq!(
        (&spec["cpus"], &spec["memory_mib"]),
        (&json!(4), &json!(4096))
    );
    assert_eq!(spec["userdata_mib"], 16384);
    assert_eq!(spec["keep_screen_on"], true);
    assert_eq!(spec["graphics"], "auto");
    assert_eq!(spec["lock_screen"], false);
    assert_eq!(spec["network"], json!({ "mode": "wifi" }));
    assert_eq!(spec["wallpaper"], "aurora");
    assert_eq!(spec["power_mode"], "balanced");
    assert_eq!(spec["root"], true);
}

#[test]
fn the_power_mode_floor_follows_the_configuration() {
    let spec = |extra: &str| {
        let config =
            format!(r#"{{"luz_config":"1.3","profile":"minimal","image":{{"id":"img"}}{extra}}}"#);
        device_spec(
            &record(&config),
            Path::new("/d"),
            Path::new("/img"),
            Path::new("/c"),
            "",
        )["power_mode"]
            .clone()
    };
    assert_eq!(spec(""), "eco");
    assert_eq!(spec(r#","power_mode":"performance""#), "performance");
}

#[test]
fn memory_goes_back_when_the_device_wants_it_and_the_pack_can() {
    let pack = std::env::temp_dir().join(format!("luz-memory-return-{}", std::process::id()));
    std::fs::create_dir_all(&pack).unwrap();
    let spec = |extra: &str| {
        let config =
            format!(r#"{{"luz_config":"1.3","profile":"minimal","image":{{"id":"img"}}{extra}}}"#);
        let crosvm = pack.join("crosvm.exe");
        device_spec(
            &record(&config),
            Path::new("/d"),
            Path::new("/img"),
            &crosvm,
            "",
        )["return_memory"]
            .clone()
    };
    assert_eq!(spec(""), false, "an older pack");
    let text = r#"{"luz_pack":"1.3","runtime":{"features":["memory_return"]}}"#;
    std::fs::write(pack.join("pack.json"), text).unwrap();
    assert_eq!(spec(""), true);
    assert_eq!(spec(r#","devices":{"balloon":false}"#), false);
    std::fs::remove_dir_all(&pack).unwrap();
}

#[test]
fn sound_comes_to_the_runtime_when_the_profile_has_it_and_the_pack_can() {
    let pack = std::env::temp_dir().join(format!("luz-host-sound-{}", std::process::id()));
    std::fs::create_dir_all(&pack).unwrap();
    let spec = |profile: &str, extra: &str| {
        let config = format!(
            r#"{{"luz_config":"1.3","profile":"{profile}","image":{{"id":"img"}}{extra}}}"#
        );
        let paths = (Path::new("/d"), Path::new("/img"), pack.join("crosvm.exe"));
        device_spec(&record(&config), paths.0, paths.1, &paths.2, "")["sound"].clone()
    };
    assert_eq!(spec("testing", ""), "crosvm", "an older pack");
    let text = r#"{"luz_pack":"1.3","runtime":{"features":["host_sound"]}}"#;
    std::fs::write(pack.join("pack.json"), text).unwrap();
    assert_eq!(spec("testing", ""), "runtime");
    assert_eq!(spec("automation", ""), "off");
    assert_eq!(
        spec("automation", r#","devices":{"sound":true}"#),
        "runtime"
    );
    std::fs::remove_dir_all(&pack).unwrap();
}

#[test]
fn the_cameras_come_to_the_runtime_when_the_image_can() {
    let image = std::env::temp_dir().join(format!("luz-camera-source-{}", std::process::id()));
    std::fs::create_dir_all(&image).unwrap();
    let config = r#"{"luz_config":"1.3","profile":"testing","image":{"id":"img"}}"#;
    let crosvm = Path::new("/c/crosvm.exe");
    let camera =
        || device_spec(&record(config), Path::new("/d"), &image, crosvm, "")["camera"].clone();
    assert_eq!(camera(), false, "an older image");
    let text = r#"{"luz_pack":"1.3","android":{"features":["layers","camera_source"]}}"#;
    std::fs::write(image.join("pack.json"), text).unwrap();
    assert_eq!(camera(), true);
    std::fs::remove_dir_all(&image).unwrap();
}

#[test]
fn the_runtime_learns_that_an_image_has_no_agent() {
    let image = std::env::temp_dir().join(format!("luz-no-agent-{}", std::process::id()));
    std::fs::create_dir_all(&image).unwrap();
    let config = r#"{"luz_config":"1.3","profile":"testing","image":{"id":"img"}}"#;
    let crosvm = Path::new("/c/crosvm.exe");
    let agent =
        || device_spec(&record(config), Path::new("/d"), &image, crosvm, "")["agent"].clone();
    assert_eq!(agent(), true, "nobody knows better");
    let text = r#"{"kind":"image","version":"1.0","platform":{"arch":"x86_64"},"files":[],
        "android":{"version":"17","api_level":37,"variant":"none","features":["guest_vulkan"]},
        "made_of":{"base":"ours","base_version":"1","system":"system.img","build":"X"}}"#;
    std::fs::write(image.join("pack.json"), text).unwrap();
    assert_eq!(agent(), false);
    std::fs::remove_dir_all(&image).unwrap();
}

#[test]
fn a_mobile_network_and_a_proxy_that_needs_the_own_stack() {
    let config = r#"{"luz_config":"1.1","profile":"testing","image":{"id":"img"},
        "network":{"mode":"mobile","country":"DE","generation":"4g","number":"+491701234567"}}"#;
    let spec = device_spec(
        &record(config),
        Path::new("/d"),
        Path::new("/img"),
        Path::new("/c"),
        "",
    );
    assert_eq!(
        spec["network"],
        json!({ "mode": "mobile", "mobile": { "country": "DE", "rat": "4g", "number": "+491701234567" } })
    );
    let runtime = std::env::temp_dir().join(format!("luz-netstack-{}", std::process::id()));
    std::fs::create_dir_all(&runtime).unwrap();
    let crosvm = runtime.join("crosvm.exe");
    assert_eq!(unsupported_member(&record(config).config, &crosvm), None);
    let proxied = r#"{"luz_config":"1.1","profile":"testing","image":{"id":"img"},
        "network":{"mode":"wifi","proxy":"socks5://127.0.0.1:1080"}}"#;
    assert_eq!(
        unsupported_member(&record(proxied).config, &crosvm),
        Some("network.proxy")
    );
    std::fs::write(runtime.join(NETSTACK_EXE), b"").unwrap();
    assert_eq!(unsupported_member(&record(proxied).config, &crosvm), None);
    let spec = device_spec(
        &record(proxied),
        Path::new("/d"),
        Path::new("/img"),
        Path::new("/c"),
        "",
    );
    assert_eq!(
        spec["network"],
        json!({ "mode": "wifi", "proxy": "socks5://127.0.0.1:1080" })
    );
    std::fs::remove_dir_all(&runtime).unwrap();
}

#[test]
fn a_proxy_of_the_list_is_named_and_never_left_out() {
    let id = "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35";
    for mode in [r#""mode":"wifi""#, r#""mode":"mobile","country":"DE""#] {
        let config = format!(
            r#"{{"luz_config":"1.4","profile":"testing","image":{{"id":"img"}},"network":{{{mode},"proxy_id":"{id}"}}}}"#
        );
        let record = record(&config);
        let paths = [
            Path::new("/d"),
            Path::new("/img"),
            Path::new("/none/crosvm"),
        ];
        let spec = device_spec(&record, paths[0], paths[1], paths[2], "");
        assert_eq!(spec["network"]["proxy"], LISTED);
        assert!(
            !LISTED.contains("://"),
            "no runtime takes it for an address"
        );
        assert_eq!(
            unsupported_member(&record.config, paths[2]),
            Some("network.proxy_id")
        );
    }
}

#[test]
fn graphics_follows_the_configuration() {
    let spec = |gpu: &str| {
        let config = format!(
            r#"{{"luz_config":"1.3","profile":"testing","image":{{"id":"img"}},"gpu":{gpu}}}"#
        );
        device_spec(
            &record(&config),
            Path::new("/d"),
            Path::new("/img"),
            Path::new("/c"),
            "key",
        )["graphics"]
            .clone()
    };
    assert_eq!(spec(r#"{"mode":"gpu"}"#), "gpu");
    assert_eq!(spec(r#"{"mode":"host-cpu"}"#), "host-cpu");
    assert_eq!(spec(r#"{"mode":"2d"}"#), "guest-cpu");
    assert_eq!(spec(r#"{}"#), "auto");
}

#[test]
fn games_get_their_rate_and_a_gamepad_when_the_pack_can() {
    let pack = std::env::temp_dir().join(format!("luz-gamepad-{}", std::process::id()));
    std::fs::create_dir_all(&pack).unwrap();
    let spec = |profile: &str, extra: &str| {
        let config = format!(
            r#"{{"luz_config":"1.4","profile":"{profile}","image":{{"id":"img"}}{extra}}}"#
        );
        let paths = (Path::new("/d"), Path::new("/img"), pack.join("crosvm.exe"));
        let spec = device_spec(&record(&config), paths.0, paths.1, &paths.2, "");
        (spec["refresh_hz"].as_u64(), spec["gamepad"] == true)
    };
    assert_eq!(spec("performance", ""), (Some(120), false), "an older pack");
    let text = r#"{"luz_pack":"1.3","runtime":{"features":["input_from_file"]}}"#;
    std::fs::write(pack.join("pack.json"), text).unwrap();
    assert_eq!(spec("performance", ""), (Some(120), true));
    assert_eq!(spec("minimal", ""), (Some(30), false));
    let own = r#","display":{"refresh_hz":90},"devices":{"gamepad":true}"#;
    assert_eq!(spec("testing", own), (Some(90), true));
    std::fs::remove_dir_all(&pack).unwrap();
}
