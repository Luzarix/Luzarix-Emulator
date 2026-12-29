// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Prepared data for `stand_in.js`: a computer, its images, and devices in every state.
(() => {
  const IMAGE = {
    id: "android-17-x86_64-20261225", path: "C:\\Images\\android-17", version: "2026.12.25", android: "17", api_level: 37, arch: "x86_64",
    variant: "none", description: "Android 17", size_bytes: 2_900_000_000, source: "catalog", devices: 4, features: ["root_switch", "layers"],
    wallpapers: ["aurora", "eclipse", "flow", "horizon", "modules"],
  };
  const PREPARED = { ...IMAGE, prepared: { prepared_at_ms: 1766500000000, size_bytes: 1_400_000_000 } };
  const OWN = {
    ...IMAGE, id: "my-build", version: "my-build", source: "imported", devices: 0,
    made_of: { base: IMAGE.id, base_version: IMAGE.version, system: "system.img", build: "Android 17 test build", notes: [] },
    check: { boots: true, boot_ms: 21000, checked_at_ms: 1766500000000 },
  };
  const PHONE = { cpus: 2, memory_mib: 2048, width: 720, height: 1280, dpi: 320, userdata_mib: 8192 };
  const HD = { ...PHONE, cpus: 4, memory_mib: 4096, width: 1080, height: 2400, dpi: 420 };
  const TABLET = { ...PHONE, cpus: 4, memory_mib: 4096, width: 1600, height: 2560, dpi: 320 };
  const CARD = { requested: "auto", mode: "gpu", reason: "", gpu: { name: "Example Graphics", kind: "discrete" } };
  const off = { boot_ms: null, error: null, progress: null, cause: null, restart: null };

  let count = 0;
  const device = (name, state = "stopped", more = {}) => {
    const { status, ...rest } = more;
    const id = `00000000-0000-4000-8000-${String(++count).padStart(12, "0")}`;
    return {
      id, name, image: IMAGE.id, created_at: 1766500000 + count, profile: PHONE, network: { mode: "wifi" }, wallpaper: IMAGE.wallpapers[count % 5],
      adb_port: 7000 + count, creator: "luzarix-manager", started_by: null, image_found: true, layers: [], health: [], prepared: false,
      suspended: false, notices: [], ...rest, status: { id, state, ...off, ...status },
    };
  };
  const on = (name, more) => device(name, "running", { profile: HD, graphics: CARD, ...more });

  const states = () => [
    on("Phone 1", { status: { boot_ms: 14200 } }),
    device("Phone 2", "booting", { status: { progress: { stage: "system", percent: 46 } } }),
    device("Checkout tests", "stopped", { suspended: true, profile: HD, graphics: CARD }),
    device("Phone 4"),
    device("Tablet", "stopped", { profile: TABLET, network: { mode: "mobile", country: "DE", operator: "26201", generation: "5g" } }),
    device("Phone 6", "stopped", { status: { cause: "vm_failed", error: "The virtual machine ended with an error." } }),
  ];
  const many = () => [
    ...states(),
    on("Regression run for the long release name of December", { prepared: true, creator: "luzarix-engine", health: [{ kind: "anr", process: "com.example.shop", count: 3, first_ms: 1, last_ms: 2 }] }),
    device("Phone 8", "starting", { status: { restart: { attempt: 1, of: 3, after_ms: 0 } } }),
    device("Phone 9", "stopping"),
    device("Old image", "stopped", { image: "android-16-x86_64-20260301", image_found: false }),
    device("Offline", "stopped", { network: { mode: "none" }, prepared: true }),
    on("Busy computer", { graphics: { ...CARD, mode: "guest-cpu", fallback: "the driver is too old" }, notices: [{ kind: "host_is_full", message: "The computer is short of memory: this device got less." }] }),
  ];

  const profile = (id, cpu_limit, count, size_mib, width, height, dpi, power_mode) => ({
    id, cpu_limit, defaults: { cpu: { count }, memory: { size_mib }, display: { width, height, dpi, refresh_hz: 60 }, devices: { sound: true, gamepad: false, balloon: true, video_decoding: true }, disks: { userdata_size_mib: 8192 }, power_mode },
  });
  const limits = (id, cpus, memory_mib, fits_at_once, bound_by) => ({ profile: id, cpus, memory_mib, fits_at_once, bound_by });
  const HOST = {
    checked_at_ms: 1766500000000,
    limits: {
      memory_mib: 32768, processors: 16, performance_processors: 8, data_free_mib: 180000,
      profiles: [limits("minimal", 2, 2048, 9, "memory"), limits("automation", 2, 2048, 9, "memory"), limits("testing", 4, 4096, 5, "memory"), limits("performance", 4, 4096, 4, "processor")],
    },
    encoders: [{ codec: "hevc", name: "Example encoder", hardware: true }, { codec: "h264", name: "Example encoder", hardware: true }],
    checks: [{ id: "hypervisor", status: "ok", message: "The hypervisor works." }, { id: "disk", status: "ok", message: "180 GB free." }],
    gpu: { tier: "vulkan", reason: "", gpus: [{ name: "Example Graphics", kind: "discrete", vendor_id: 1, device_id: 1, driver: "1.0", vulkan: "1.4", texture_frames: true }], chosen: 0 },
  };
  const overview = (devices, images = [IMAGE], problems = []) => ({
    settings: { images_dir: "", stop_on_exit: true, share_clipboard: true }, data_dir: "C:\\Data\\luzarix", images_dir: "C:\\Images",
    runtime: { ready: problems.length === 0, problems }, images, devices, layers: [], prepare: true,
  });
  const NOTHING = { needs_runtime: false, needs_image: false, source: "https://example.org/releases", release: "0.1.0", items: [], problems: [], unreachable: null };
  const ITEMS = [
    { kind: "runtime", id: "runtime", version: "0.2.14", size_bytes: 310_000_000, download_bytes: 120_000_000 },
    { kind: "image", id: IMAGE.id, version: IMAGE.version, android: "17", size_bytes: 2_900_000_000, download_bytes: 1_100_000_000 },
  ];
  const stays = () => new Promise(() => {});

  const answers = (view, more = {}) => ({
    overview: () => view, first_run: NOTHING, host_check: HOST, prerequisites: { vc_runtime: { ready: true } }, device_idle: false,
    profiles: [
      profile("minimal", 2, 2, 2048, 720, 1280, 320, "eco"), profile("automation", 4, 2, 2048, 720, 1280, 320, "balanced"),
      profile("testing", 8, 4, 4096, 1080, 1920, 420, "balanced"), profile("performance", 8, 4, 4096, 1080, 1920, 420, "performance"),
    ],
    network_catalog: [{ code: "DE", name: "Germany", operators: [{ code: "26201", name: "Telekom" }] }, { code: "US", name: "United States", operators: [{ code: "310260", name: "T-Mobile" }] }],
    access_list: { network: { tls: true, origins: [], hosts: [] }, tokens: [] }, list_snapshots: [], streams: [], watch_device: null, proxies_list: [],
    get_device_config: { state: "stopped", creator: "luzarix-manager", config: { name: "Phone 1", profile: "testing", image: IMAGE.id } },
    start_device: ({ id }, { emit }) => {
      const status = { id, ...off, state: "starting" };
      emit("device-state", status);
      return status;
    },
    stop_device: ({ id }, { emit }) => emit("device-state", { id, ...off, state: "stopping" }),
    default_settings: view?.settings ?? null, save_settings: ({ settings }) => ({ ...view, settings }),
    delete_device: () => null, open_device_window: () => null,
    create_device: () => Promise.reject({ kind: "invalid", message: "A device with this name exists already.", detail: null }),
    ...more,
  });

  const SCENES = {
    states: () => answers(overview(states(), [IMAGE])),
    five: () => answers(overview(states().slice(0, 5))),
    empty: () => answers(overview([])),
    one: () => answers(overview([device("Phone 1")])),
    one_running: () => answers(overview([on("Phone 1")])),
    many: () => answers(overview(many(), [PREPARED, OWN]), { device_idle: ({ id }) => id.endsWith("7") }),
    // Starts that take their time, one of them refused.
    many_starts: () => answers(overview(many(), [PREPARED, OWN]), {
      start_device: ({ id }, { emit }) => new Promise((done, refuse) => window.setTimeout(() => {
        if (id.endsWith("6")) return refuse({ kind: "resource", message: "The computer has too little free memory for this device.", detail: null });
        const status = { id, ...off, state: "starting" };
        emit("device-state", status);
        done(status);
      }, window.__slow ?? 60)),
    }),
    first_run: () => answers(overview([], [], [{ id: "runtime_pack", message: "" }, { id: "images_folder", message: "" }]), { first_run: { ...NOTHING, needs_runtime: true, needs_image: true, items: ITEMS } }),
    downloading: () => answers(overview([], [], [{ id: "runtime_pack", message: "" }]), { first_run: { ...NOTHING, needs_runtime: true, needs_image: true, items: ITEMS }, runtime_pull: stays, images_pull: stays }),
    loading: () => answers(null, { overview: stays }),
    no_service: () => answers(null, { overview: () => Promise.reject({ kind: "io", message: "The emulator service does not answer." }) }),
    not_ready: () => answers(overview(states().slice(3, 5), [IMAGE], [{ id: "runtime_program", message: "" }])),
    // An answer no service gives: the interface fails, and says so.
    fault: () => answers({ ...overview([]), devices: [null] }),
    hypervisor: () => answers(overview([], [IMAGE], [{ id: "hypervisor_feature", message: "" }])),
  };
  // The other `scenes_*.js` add the rest; `stand_in.js` picks one.
  window.__scenes = Object.fromEntries(Object.entries(SCENES).map(([name, make]) => [name, () => ({ answers: make() })]));
  window.__parts = { IMAGE, PREPARED, OWN, NOTHING, ITEMS, CARD, HD, answers, overview, states, many, device, on, stays };
})();
