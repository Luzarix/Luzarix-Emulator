// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Typed bridge to the Rust side (`src-tauri/src/commands`): commands, their data and the events. */

import { plain } from "./words";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type DeviceState = "stopped" | "starting" | "booting" | "running" | "stopping";

export type BootStage = "vm" | "kernel" | "init" | "system" | "zygote" | "graphics" | "framework" | "completed";

/** Why a device ended on its own (ADR 0021, ADR 0046). */
export type StopCause = "gpu_lost" | "vm_failed" | "not_responding";

export interface StateReport {
  id: string;
  state: DeviceState;
  boot_ms: number | null;
  error: string | null;
  /** While booting: how far the start is. */
  progress: { stage: BootStage; percent: number } | null;
  /** With `stopped`: the device ended on its own for a known cause (ADR 0021). */
  cause: StopCause | null;
  /** With `starting`: the service started it again on its own after a lost graphics card (ADR 0021). */
  restart: { attempt: number; of: number; after_ms: number } | null;
}

export interface Profile {
  cpus: number;
  memory_mib: number;
  width: number;
  height: number;
  dpi: number;
  userdata_mib: number;
}

/** At most one of the two: a proxy of the service's list (ADR 0049), or an address in the device's own configuration,
 *  shown without its user and password. */
interface Upstream {
  proxy_id?: string;
  proxy?: string;
}

export type Network =
  | ({ mode: "wifi" } & Upstream)
  | { mode: "none" }
  | ({ mode: "mobile"; country: string; operator: string; generation: string } & Upstream);

/** Kinds of trouble inside Android the service counts (ADR 0014). */
export type HealthKind = "anr" | "crash" | "native_crash" | "system_restart" | "service_restarts" | "low_memory" | "not_responding";

export interface HealthIssue {
  kind: HealthKind;
  /** Package, process or init service; `system` for restarts and memory. */
  process: string;
  reason?: string;
  count: number;
  first_ms: number;
  last_ms: number;
}

/** One Vulkan device of the host (ADR 0018). */
export interface GpuInfo {
  name: string;
  kind: "integrated" | "discrete" | "virtual" | "cpu" | "other";
  vendor_id: number;
  device_id: number;
  driver: string;
  vulkan: string;
  luid?: string;
  texture_frames: boolean;
  /** A known problem of its driver: `Automatic` does not use it. */
  issue?: string;
}

/** How a device draws: what it asked for, what it runs with, and why. */
export interface DeviceGraphics {
  requested: Graphics;
  mode: Exclude<Graphics, "auto">;
  reason: string;
  gpu?: GpuInfo;
  /** Set when `Automatic` found a graphics card and could not use it. */
  fallback?: string;
}

/** `host.check` of the service: readiness rows and what `Automatic` graphics gives here. */
export interface HostCheck {
  checked_at_ms: number;
  limits?: HostLimits;
  /** What a screen stream can be sent as here (lea/1 1.9), the best codec first. */
  encoders?: { codec: "h264" | "hevc" | "av1"; name: string; hardware: boolean }[];
  checks: { id: string; status: "ok" | "warning" | "blocker" | "unknown"; message: string; hint?: string }[];
  gpu: {
    tier: "vulkan" | "compat" | "software";
    reason: string;
    gpus: GpuInfo[];
    chosen?: number;
    probe?: { ok: boolean; ms: number; error?: string; cached: boolean };
    memory?: { total_mb: number; available_mb?: number };
  };
}

export interface Device {
  id: string;
  name: string;
  image: string;
  created_at: number;
  profile: Profile;
  network: Network;
  wallpaper: string;
  adb_port: number;
  /** The program that created it: `luzarix-manager`, `luzctl`, `luzarix-engine`, … */
  creator: string;
  /** The program that started the running instance. */
  started_by: string | null;
  status: StateReport;
  image_found: boolean;
  /** Ids of its layers (a Google services package). */
  layers: string[];
  /** Trouble inside Android since its start, the newest first. */
  health: HealthIssue[];
  /** How the running (or last) instance draws; absent before its first start. */
  graphics?: DeviceGraphics | null;
  /** Made from its image's prepared disk (lea/1 1.9). */
  prepared: boolean;
  /** Off, and the next start goes on where it was (ADR 0040). */
  suspended: boolean;
  /** What the running instance made of a saved state it found. */
  restored?: { resumed: boolean; refused?: string } | null;
  /** Things about the running instance that are no error (ADR 0046). */
  notices?: RunNotice[];
}

export interface RunNotice {
  kind: "host_is_full";
  message: string;
}

/** What limits the number of devices (ADR 0046). */
export type Bound = "memory" | "processor" | "graphics_memory" | "disk";

/** `host.check` `limits`: what a device of each profile gets on this computer and how many run at once. */
export interface HostLimits {
  memory_mib: number;
  processors: number;
  performance_processors?: number;
  data_free_mib: number;
  disk_write_mib_s?: number;
  profiles: { profile: string; cpus: number; memory_mib: number; fits_at_once: number; bound_by: Bound }[];
}

export interface Image {
  id: string;
  path: string;
  version: string;
  android: string;
  api_level: number;
  arch: string;
  variant: string;
  description: string;
  size_bytes: number;
  /** Wallpaper variants it offers; absent when none (the service leaves empty lists out). */
  wallpapers?: string[];
  source: "catalog" | "imported";
  /** Devices that boot it. */
  devices: number;
  /** What the image's own software supports; `layers`: it can carry a Google services package. */
  features?: string[];
  /** Made of a system image of the user's over an installed one (lea/1 1.9). */
  made_of?: { base: string; base_version: string; system: string; build: string; notes?: string[] };
  /** The test boot of an imported image. */
  check?: BootCheck;
  /** The disk on which Android already did the work of its first start (lea/1 1.9); absent without one. */
  prepared?: { prepared_at_ms: number; size_bytes: number };
}

/** How the test boot of an imported image went. */
export interface BootCheck {
  boots: boolean;
  boot_ms?: number;
  stage?: string;
  error?: string;
  checked_at_ms: number;
}

/** `images.import` under way. */
export interface ImportProgress {
  path: string;
  stage: "unpack" | "check" | "copy" | "index" | "boot";
  percent: number;
}

/** `images.prepare` under way; `percent` is of the stage. */
export interface PrepareProgress {
  image: string;
  version: string;
  stage: "boot" | "settle" | "stop" | "keep";
  percent: number;
}

/** A failed preparation: `cancelled`, `busy` or another error of the service. */
export interface PrepareError {
  kind: string;
  message: string;
}

/** A package of system apps the service built into a layer (a Google services package). */
export interface Layer {
  id: string;
  name: string;
  kind: "google_services" | "files";
  arch: string;
  /** Android API level it is for; 0 when the package does not say. */
  api_level: number;
  partitions: string[];
  packages: string[];
  added_permissions: number;
  source: { name: string; sha256?: string };
  size_bytes: number;
  devices: number;
  added_at_ms: number;
  /** Set for a layer made from a recipe (ADR 0033). */
  recipe?: { image?: string; removed: string[]; setup: string[] };
}

/** Microsoft's Visual C++ runtime, which the emulator's programs need (ADR 0026). */
export interface VcRuntime {
  ready: boolean;
  message: string;
  download_url: string;
  /** What "Install" runs. */
  command: string;
}

export interface InstallReport {
  result: "installed" | "restart_needed" | "cancelled";
  ready: boolean;
  message: string;
}

/** A runtime pack or an image the newest release carries (lea/1 1.8). */
export interface CatalogItem {
  kind: "runtime" | "image";
  id: string;
  version: string;
  android?: string;
  /** Size once installed. */
  size_bytes: number;
  download_bytes: number;
}

/** A failed download call: `download` (with the address), `cancelled`, `busy` or another error of the service. */
export interface DownloadError {
  kind: string;
  message: string;
  address: string | null;
}

/** What is missing for a first device and the items that get it, in their order. */
export interface FirstRun {
  needs_runtime: boolean;
  needs_image: boolean;
  source: string;
  release: string;
  items: CatalogItem[];
  problems: string[];
  /** The catalog could not be downloaded or trusted. */
  unreachable: DownloadError | null;
}

/** `pull.progress`; `item` is `<id>@<version>`. */
export interface PullProgress {
  item: string;
  kind: "runtime" | "image";
  stage: "manifest" | "download" | "unpack" | "install";
  percent: number;
  bytes: number;
  total: number;
}

/** `layers.add` under way. */
export interface LayerProgress {
  path: string;
  /** `pull`: a refresh reads the newer apps from a device (ADR 0016). */
  stage: "pull" | "read" | "check" | "build";
  percent: number;
}

/** What the registration helper of an uncertified device needs. */
export interface Registration {
  /** The device's Google Services Framework id; null until it checked in with Google. */
  gsf_id: string | null;
  page: string;
}

export interface Settings {
  /** Empty: the service's default folder. */
  images_dir: string;
  /** Closing the manager stops the devices it started. */
  stop_on_exit: boolean;
  /** Text copied on a device reaches the computer's clipboard, and Ctrl+V sets the device's. */
  share_clipboard: boolean;
}

/** One thing that keeps devices from starting, as the service names it. */
/** What "Turn on" of the hypervisor card did. */
export type TurnOn = { result: "restart_needed" } | { result: "refused" } | { result: "failed"; code: number };

export interface Problem {
  id: string;
  message: string;
}

export interface Overview {
  settings: Settings;
  /** The service's data folder. */
  data_dir: string;
  /** The folder images are in now. */
  images_dir: string;
  runtime: { ready: boolean; problems: Problem[] };
  images: Image[];
  devices: Device[];
  layers: Layer[];
  /** The service has prepared disks (lea/1 1.9). */
  prepare: boolean;
}

export interface Country {
  code: string;
  name: string;
  operators: { code: string; name: string }[];
}

/** A new device's hardware; a member left out is the service's choice. */
export interface DraftHardware {
  cpus?: number;
  memory_mib?: number;
  width: number;
  height: number;
  dpi: number;
}

/** A new device; its wallpaper is chosen at random by the manager. */
export interface DeviceDraft {
  name: string;
  image: string;
  profile: DraftHardware;
  network: Network;
  layers?: string[];
  /** `auto` (the default) picks the host GPU when it can render Android. */
  graphics?: Graphics;
  /** `false`: start from the plain image even when it is prepared. */
  prepared?: boolean;
  /** `luz-config` `profile`; absent: the manager's usual one. */
  usage?: string;
  power_mode?: string;
  /** Only `false` is sent: `adb root` and `su` give nothing. */
  root?: false;
  /** Optional apps of the image the device has (ADR 0051). */
  apps?: string[];
  /** IANA name; absent: that of the place the device goes online from (ADR 0053). */
  time_zone?: string;
}

export type Graphics = "auto" | "gpu" | "host-cpu" | "guest-cpu";

export interface Bounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The device window's layout around the screen, CSS pixels. */
export interface Frame {
  top: number;
  right: number;
}

export interface ScreenStats {
  live: boolean;
  fps: number;
  latency_ms: number;
  error: string | null;
}

export type DeviceButton = "back" | "home" | "recents" | "volume_up" | "volume_down";

/** A device's screen sent to a WHIP server (lea/1 `stream.*`, ADR 0023). */
export interface StreamInfo {
  id: string;
  /** The device's id. */
  device: string;
  url: string;
  state: "connecting" | "live" | "ended";
  fps: number;
  bitrate_kbps: number;
  /** Carries what the device plays; `false` also when the server refused the sound. */
  sound?: boolean;
  /** Why there is no sound though it was asked for. */
  sound_error?: string;
  /** What is sent, once the server has answered. */
  codec?: "h264" | "hevc" | "av1";
  /** Known once the frame source is open. */
  source?: "textures" | "pixels";
  encoder?: string;
  hardware?: boolean;
  /** Frames sent so far. */
  frames: number;
  started_at_ms: number;
  /** With `ended`. */
  reason?: "stopped" | "client_gone" | "device_stopped" | "server" | "error";
  error?: string;
  /** Publication in the frame ring → hand-over to WebRTC over the last frames (lea/1 1.7). */
  latency?: { p50_us: number; p95_us: number; frames: number };
}

/** What the stream dialog asks for; left out, the service's defaults (30 fps, 4000 kbit/s). */
export interface StreamDraft {
  url: string;
  token?: string;
  fps?: number;
  bitrate_kbps?: number;
  sound?: boolean;
  /** Left out: H.264. */
  codec?: "auto" | "hevc" | "av1";
}

/** One profile of `profiles.list` (lea/1 1.9); `defaults` are members of `luz-config`. */
export interface ProfileInfo {
  id: string;
  cpu_limit: number;
  defaults: {
    cpu?: { count?: number };
    memory?: { size_mib?: number };
    display?: { width?: number; height?: number; dpi?: number; refresh_hz?: number };
    devices?: { sound?: boolean; gamepad?: boolean; balloon?: boolean; video_decoding?: boolean };
    disks?: { userdata_size_mib?: number };
    power_mode?: string;
  };
}

/** What a configuration gets for the members it leaves out, as far as the service said. */
export interface ProfileDefaults {
  cpu_limit: number;
  cpus?: number;
  memory_mib?: number;
  width?: number;
  height?: number;
  dpi?: number;
  refresh_hz?: number;
  sound?: boolean;
  gamepad?: boolean;
  balloon?: boolean;
  video_decoding?: boolean;
  userdata_mib?: number;
  power_mode?: string;
}

/** A device's configuration (`luz-config`) as the service holds it. */
export interface DeviceConfigView {
  state: DeviceState;
  creator: string;
  config: Record<string, unknown>;
}

/** An error of a command: `kind` to branch on, `message` to show. */
export interface CommandError {
  kind: "invalid" | "not_found" | "state" | "runtime" | "control" | "io";
  message: string;
  /** The member the service refused (`update_device_config`). */
  detail?: string | null;
}

export function errorMessage(error: unknown): string {
  return plain(error && typeof error === "object" && "message" in error ? String((error as CommandError).message) : String(error));
}

export const api = {
  overview: () => invoke<Overview>("overview"),
  hostCheck: (refresh = false) => invoke<HostCheck>("host_check", { refresh }),
  prerequisites: () => invoke<{ vc_runtime: VcRuntime }>("prerequisites"),
  installVcRuntime: () => invoke<InstallReport>("install_vc_runtime"),
  turnOnHypervisor: () => invoke<TurnOn>("turn_on_hypervisor"),
  restartWindows: () => invoke<void>("restart_windows"),
  saveSettings: (settings: Settings) => invoke<Overview>("save_settings", { settings }),
  defaultSettings: () => invoke<Settings>("default_settings"),
  networkCatalog: () => invoke<Country[]>("network_catalog"),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),

  firstRun: (refresh: boolean) => invoke<FirstRun>("first_run", { refresh }),
  runtimePull: (version: string) => invoke<void>("runtime_pull", { version }),
  imagesPull: (image: string, version: string) => invoke<void>("images_pull", { image, version }),
  cancelPull: (item: string) => invoke<void>("pull_cancel", { item }),

  pickImage: (folder: boolean) => invoke<string | null>("pick_image", { folder }),
  /** `null`: the file is a system image alone, and `base` is to be chosen. */
  importImage: (path: string, base?: string) => invoke<Image | null>("import_image", { path, base }),
  deleteImage: (id: string) => invoke<void>("delete_image", { id }),
  /** Resolves once the prepared disk is kept; rejects with `PrepareError`. */
  prepareImage: (image: string, again: boolean) => invoke<void>("prepare_image", { image, again }),
  cancelPrepareImage: (image: string) => invoke<void>("cancel_prepare_image", { image }),
  deletePreparedImage: (image: string) => invoke<void>("delete_prepared_image", { image }),
  pickPackage: () => invoke<string | null>("pick_package"),
  addLayer: (path: string, name?: string) => invoke<Layer>("add_layer", { path, name }),
  /** A new layer from `layer` and the apps that updated themselves on the running `device` (ADR 0016). */
  refreshLayer: (layer: string, device: string) => invoke<Layer>("refresh_layer", { layer, device }),
  deleteLayer: (id: string) => invoke<void>("delete_layer", { id }),
  googleRegistration: (id: string) => invoke<Registration>("google_registration", { id }),
  openRegistrationPage: () => invoke<void>("open_registration_page"),

  createDevice: (draft: DeviceDraft) => invoke<Device>("create_device", { draft }),
  renameDevice: (id: string, name: string) => invoke<Device>("rename_device", { id, name }),
  getDeviceConfig: (id: string) => invoke<DeviceConfigView>("get_device_config", { id }),
  updateDeviceConfig: (id: string, config: Record<string, unknown>) => invoke<void>("update_device_config", { id, config }),
  /** Empty when the service has no `profiles.list`. */
  profiles: () => invoke<ProfileInfo[]>("profiles"),
  saveConfigFile: (name: string, text: string) => invoke<boolean>("save_config_file", { name, text }),
  loadConfigFile: () => invoke<string | null>("load_config_file"),
  deleteDevice: (id: string) => invoke<void>("delete_device", { id }),
  startDevice: (id: string, cold?: boolean) => invoke<StateReport>("start_device", { id, cold }),
  stopDevice: (id: string) => invoke<void>("stop_device", { id }),
  pressButton: (id: string, button: DeviceButton) => invoke<void>("press_button", { id, button }),
  typeText: (id: string, text: string) => invoke<void>("type_text", { id, text }),
  deviceVideo: (id: string) => invoke<{ codecs?: string[]; problem?: string } | null>("device_video", { id }),
  openDeviceWindow: (id: string) => invoke<void>("open_device_window", { id }),

  deviceFrame: (id: string, frame: Frame) => invoke<void>("device_frame", { id, frame }),
  screenAttach: (id: string, bounds: Bounds) => invoke<void>("screen_attach", { id, bounds }),
  screenBounds: (id: string, bounds: Bounds) => invoke<void>("screen_bounds", { id, bounds }),
  screenDetach: (id: string) => invoke<void>("screen_detach", { id }),
  screenshot: (id: string) => invoke<string>("screenshot", { id }),

  startStream: (id: string, draft: StreamDraft) => invoke<StreamInfo>("start_stream", { id, draft }),
  stopStream: (stream: string) => invoke<void>("stop_stream", { stream }),
  /** Every stream of the service, from any program. */
  streams: () => invoke<StreamInfo[]>("streams"),
};

/** A message about one device; the tone is absent for a failure. */
export interface DeviceNotice {
  id: string;
  message: string;
  tone?: "info" | "error";
}

export const events = {
  deviceState: (handler: (report: StateReport) => void): Promise<UnlistenFn> =>
    listen<StateReport>("device-state", (event) => handler(event.payload)),
  deviceNotice: (handler: (notice: DeviceNotice) => void): Promise<UnlistenFn> =>
    listen<DeviceNotice>("device-notice", (event) => handler(event.payload)),
  /** A device appeared, changed or went (from any program using the emulator service). */
  devicesChanged: (handler: () => void): Promise<UnlistenFn> => listen("devices-changed", () => handler()),
  layerProgress: (handler: (progress: LayerProgress) => void): Promise<UnlistenFn> =>
    listen<LayerProgress>("layer-progress", (event) => handler(event.payload)),
  layersChanged: (handler: () => void): Promise<UnlistenFn> => listen("layers-changed", () => handler()),
  importProgress: (handler: (progress: ImportProgress) => void): Promise<UnlistenFn> =>
    listen<ImportProgress>("image-import-progress", (event) => handler(event.payload)),
  pullProgress: (handler: (progress: PullProgress) => void): Promise<UnlistenFn> =>
    listen<PullProgress>("pull-progress", (event) => handler(event.payload)),
  prepareProgress: (handler: (progress: PrepareProgress) => void): Promise<UnlistenFn> =>
    listen<PrepareProgress>("image-prepare-progress", (event) => handler(event.payload)),
  /** A preparation ended, with a disk or without, or a prepared disk was deleted. */
  imageUpdated: (handler: (image: { id: string }) => void): Promise<UnlistenFn> =>
    listen<{ id: string }>("image-updated", (event) => handler(event.payload)),
  serviceConnected: (handler: () => void): Promise<UnlistenFn> => listen("service-connected", () => handler()),
  screenStats: (handler: (stats: ScreenStats) => void): Promise<UnlistenFn> =>
    listen<ScreenStats>("screen-stats", (event) => handler(event.payload)),
  /** A screen stream changed state (any program's). */
  streamState: (handler: (stream: StreamInfo) => void): Promise<UnlistenFn> =>
    listen<StreamInfo>("stream-state", (event) => handler(event.payload)),
};

/** The device states in which the device is on (its window may be open). */
export function isOn(state: DeviceState): boolean {
  return state !== "stopped";
}
