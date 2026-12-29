// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// More scenes over the parts of `scenes.js`: the pages full of data, the dialogs, and the window of one device.
(() => {
  const { IMAGE, PREPARED, OWN, NOTHING, answers, overview, states, many, on, stays } = window.__parts;
  const more = (name, make) => (window.__scenes[name] = make);

  const layer = (id, name, extra) => ({
    id, name, kind: "files", arch: "x86_64", api_level: 37, partitions: [], packages: [], added_permissions: 0, source: { name: `${id}.zip` },
    size_bytes: 84_000_000, devices: 0, added_at_ms: 1766500000000, ...extra,
  });
  const GOOGLE = layer("google", "Google services", { kind: "google_services", source: { name: "LiteGapps-x86_64-17.0-20261201-official.zip" }, packages: Array(6).fill("app"), size_bytes: 412_000_000, devices: 1 });
  const SHOP = layer("shop", "Shop test build", { recipe: { image: IMAGE.id, removed: [], setup: [] }, devices: 2 });
  const FAILED = { ...OWN, variant: "gapps", id: "vendor-build-with-a-very-long-folder-name-2026-12", version: "2026.12.01", check: { boots: false, stage: "system", error: "the system server ended again and again", checked_at_ms: 1 } };

  const ACCESS = {
    network: {
      listening: "192.168.1.20:7440", tls: true, certificate_sha256: "3F:9A:11:C4:77:0B:5E:21:8D:90:AF:42:6C:1E:D3:58:3F:9A:11:C4:77:0B:5E:21:8D:90:AF:42:6C:1E:D3:58",
      certificate_file: "C:\\Data\\certificate.pem", origins: ["https://panel.example"], hosts: [],
      computer_addresses: [{ address: "192.168.1.20", connection: "Ethernet" }, { address: "10.8.0.2", connection: "VPN" }],
    },
    tokens: [
      { name: "laptop", rights: "control", created_at_ms: 1, last_used_at_ms: Date.now() - 300_000, connections: 1 },
      { name: "wall-panel-in-the-test-room", rights: "view", devices: [], created_at_ms: 1, connections: 0 },
    ],
  };
  const SNAPSHOTS = [
    { name: "clean", size_bytes: 1_900_000_000, created_at: "2026-12-20T10:12:00Z", memory: true },
    { name: "before the update", size_bytes: 2_300_000_000, created_at: "2026-12-22T17:40:00Z" },
    { name: "old", size_bytes: 1_100_000_000, created_at: "2026-10-02T08:05:00Z", problem: "It was made with the image `android-16-x86_64`, which is not installed." },
  ];
  const REPORT = {
    name: "Shop test build", problems: [], warnings: [{ line: 14, member: "apps[1]", message: "the app asks for `SYSTEM_ALERT_WINDOW`" }],
    apps: [{ package: "com.example.shop", version_name: "4.2.0", install: "user" }, { package: "com.example.agent", version_name: "1.0", install: "system" }],
    files: 12, removed: ["com.android.calendar"], scripts: ["setup.sh"], setup: ["properties", "apps"], size_bytes: 84_000_000,
  };
  const BROKEN = { ...REPORT, warnings: [], problems: [{ line: 8, member: "files[2].to", message: "`/proc/x` is not a place a layer can hold" }, { line: 21, member: "apps[0].file", message: "the file is not there" }] };
  const CONFIG = {
    luz_config: "1.4", name: "Phone 1", profile: "testing", image: { id: IMAGE.id }, cpu: { count: 3 }, display: { width: 720, height: 1280, dpi: 320, keep_on: true },
    network: { mode: "wifi", proxy: "socks5://user:secret@proxy.example:1080" }, power_mode: "balanced",
  };
  const DATA = {
    get_device_config: { state: "stopped", creator: "luzarix-manager", config: CONFIG }, list_snapshots: SNAPSHOTS, access_list: ACCESS,
    update_device_config: () => Promise.reject({ kind: "invalid", message: "`cpus` does not fit", detail: "cpu.count" }),
    add_token: { name: "laptop", token: "luz_4f0c9b7ae2d84f5c8d2f1b6e7a90c3d5" }, suspend_device: "`gpu` graphics cannot be saved while an app draws with it.",
    diagnose_device: { path: "C:\\Data\\luzarix\\reports\\Phone 1 2026-12-24.zip", size_bytes: 3_400_000, files: Array(14).fill({ name: "a", size_bytes: 1 }), left_out: [{ name: "trace.pftrace", reason: "the device does not run" }] },
    google_registration: { gsf_id: "3f5a9c0b77e1d284", page: "" }, pick_recipe_folder: "C:\\Images\\shop", check_recipe: REPORT, build_recipe: stays,
    device_video: null, pick_image: "C:\\Images\\system.img", import_image: () => null,
  };
  const full = () => {
    const devices = many();
    ACCESS.tokens[1].devices = devices.slice(0, 2).map((device) => device.id);
    return { ...overview(devices, [PREPARED, OWN, FAILED]), layers: [GOOGLE, SHOP] };
  };

  more("full", () => ({ answers: answers(full(), DATA) }));
  more("broken_recipe", () => ({ answers: answers(full(), { ...DATA, check_recipe: BROKEN }) }));
  more("importing", () => ({ answers: answers(full(), { ...DATA, import_image: ({ path }, { emit }) => (emit("image-import-progress", { path, stage: "copy", percent: 38 }), stays()) }) }));
  more("access_off", () => ({ answers: answers(overview(states()), { ...DATA, access_list: { network: { ...ACCESS.network, listening: undefined }, tokens: [] } }) }));
  more("access_broken", () => ({ answers: answers(overview(states()), { ...DATA, access_list: { network: { ...ACCESS.network, listening: undefined, problem: "the port 7440 is taken by another program" }, tokens: [] } }) }));
  more("not_ready_settings", () => ({ answers: answers(overview(states(), [IMAGE], [{ id: "runtime_pack", message: "" }, { id: "other", message: "`luzvm` is too old" }])) }));
  more("no_images", () => ({ answers: answers(overview([], [])) }));
  more("unreachable", () => ({
    answers: answers(overview([], [], [{ id: "runtime_pack", message: "" }]), {
      first_run: { ...NOTHING, needs_runtime: true, needs_image: true, unreachable: { kind: "download", message: "the address answered with 404", address: "https://example.org/releases/latest/catalog.json" } },
    }),
  }));
  more("virtualization", () => ({ answers: answers(overview([], [IMAGE], [{ id: "virtualization_off", message: "" }])) }));
  more("restart", () => ({ answers: answers(overview([], [IMAGE], [{ id: "hypervisor_idle", message: "" }])) }));
  more("vc_runtime", () => ({
    answers: answers(overview([]), {
      prerequisites: { vc_runtime: { ready: false, message: "the Visual C++ runtime is not installed", download_url: "https://aka.ms/vc14/vc_redist.x64.exe", command: "vc_redist.x64.exe /install /passive /norestart" } },
    }),
  }));

  // The window of one device. The screen itself is a native surface: only its place is seen here.
  const MAP = {
    format: "luz_keymap/1", package: "com.example.game", name: "com.example.game",
    items: [
      { type: "stick", up: "KeyW", down: "KeyS", left: "KeyA", right: "KeyD", at: [0.25, 0.75], radius: 0.16 },
      { type: "tap", key: "Space", at: [0.8, 0.8] }, { type: "swipe", key: "KeyE", from: [0.55, 0.45], to: [0.8, 0.35], ms: 200 }, { type: "look", key: "MouseRight", at: [0.65, 0.6], speed: 1 },
    ],
  };
  const SOUND = { playing: true, recording: false, volume: 70, muted: false, input: "silence", input_file: null };
  const CAMERA = { ready: true, back: false, front: false, source: "test_picture", name: null, problem: null };
  const windowOf = (device, extra = {}, sound = SOUND, camera = CAMERA) => ({
    window: `device-${device.id}`,
    answers: answers(overview([device]), {
      watch_device: ({ id }, { emit }) => {
        emit("device-audio", { id, state: sound, problem: null });
        emit("device-camera", { id, state: camera, unsupported: false });
      },
      device_frame: null, screen_attach: null, screen_bounds: null, screen_detach: null, keymap_keys: null, keymap_lock: null, gamepad_state: null, window_in_front: true, in_front: true,
      app_in_front: ({ since }) => (since === undefined ? { generation: 1, package: "com.example.game" } : stays()), keymap_load: JSON.stringify(MAP), screen_still: () => Promise.reject({ message: "" }),
      camera_webcams: { webcams: [{ id: "1", name: "Example webcam" }] }, get_device_config: { state: "running", creator: "", config: { profile: "testing" } }, ...extra,
    }),
  });
  more("window_booting", () => windowOf(states()[1]));
  more("window_running", () => windowOf(on("Phone 1")));
  more("window_busy", () =>
    windowOf(on("Phone 1"), { streams: [{ id: "s", device: "", state: "live" }] }, { ...SOUND, input: "microphone", recording: true }, { ...CAMERA, source: "webcam", name: "Example webcam", front: true, problem: "the webcam is used by another program" }),
  );
})();
