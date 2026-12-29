// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

/** vCPU count and features hidden from the guest (compatibility tests). */
export interface CpuConfig {
  count?: number | null;
  /** CPUID / ID register features masked out (`avx512f`, `sha`); required `lvb/1` features cannot be hidden. */
  hidden_features?: string[];
}

/** Device configuration file. */
export interface DeviceConfig {
  /** Path or URL of `config.schema.json`, for editors; ignored by `luzvm`. */
  $schema?: string | null;
  /** 1.4: optional apps of the image the device has (`clock`; the image's features `app_<name>`, ADR 0051). Absent: none. */
  apps?: string[];
  /** Extra `androidboot.*` properties passed through bootconfig. */
  boot_properties?: Record<string, string>;
  cpu?: CpuConfig | null;
  devices?: OptionalDevices | null;
  disks?: DiskConfig | null;
  display?: DisplayConfig | null;
  gpu?: GpuConfig | null;
  image: ImageRef;
  kernel?: KernelConfig | null;
  /** 1.2: ids of the user's layers the device has, lowest first (ADR 0012, `lea/1` `layers.*`). */
  layers?: string[];
  /** Format version `1.<minor>`. */
  luz_config: string;
  memory?: MemoryConfig | null;
  /** 1.1: the device's network; absent means Wi-Fi. */
  network?: NetworkConfig | null;
  power_mode?: PowerMode | null;
  profile: Profile;
  /** 1.4: what the service does when the device fails or freezes (ADR 0046). */
  recovery?: RecoveryConfig | null;
  /**
   * 1.4: `false` closes root for programs and people: `adb root` and `su` refuse (ADR 0030). A safety switch, not a
   * disguise: the image stays a debug build and says so. Absent: root is open.
   */
  root?: boolean | null;
  /** 1.4: IANA time zone (`Europe/Berlin`). Absent: that of the place the device goes online from (ADR 0053). */
  time_zone?: string | null;
  /**
   * 1.1: one of the wallpaper variants the image offers (`docs/packs.md`); absent: a random one,
   * chosen at creation and kept.
   */
  wallpaper?: string | null;
}

/** Sizes of per-device disks. */
export interface DiskConfig {
  userdata_size_mib?: number | null;
}

/** Main display. */
export interface DisplayConfig {
  dpi?: number | null;
  height?: number | null;
  /**
   * 1.1: the screen never goes dark — no timeout, no lock screen, the power key does nothing
   * (ADR 0007, 0008); for a device on a desk in a window. Absent: off.
   */
  keep_on?: boolean | null;
  /** 30, 60, 90 or 120. 30 is a display of 60 Hz on which Android renders at most 30 frames a second (ADR 0042). */
  refresh_hz?: number | null;
  width?: number | null;
}

/** Mobile network generation. */
export type Generation = "2g" | "3g" | "4g" | "5g";

/** GPU choice. */
export interface GpuConfig {
  mode?: GpuMode | null;
}

/**
 * Graphics path of the guest. The values of 1.0–1.2 are still read: `2d` = `guest-cpu`,
 * `gfxstream` = `gpu`.
 */
export type GpuMode =
  /**
   * 1.3: `gpu` when the host can render the guest (a GPU with Vulkan), otherwise `guest-cpu`;
   * a device that cannot start on the GPU starts on `guest-cpu` with a notice.
   */
  | "auto"
  /** The host GPU renders: the guest's ANGLE on the gfxstream Vulkan driver, the host's Vulkan driver. */
  | "gpu"
  /** 1.3: the same stream rendered by SwiftShader on the host. */
  | "host-cpu"
  /** SwiftShader in the guest, 2D scanout (phase A; works everywhere). */
  | "guest-cpu";

/** Which Android image the device boots (`docs/packs.md`). */
export interface ImageRef {
  /** Image pack id (`android-17-x86_64-none`). */
  id: string;
  /** Pack version; absent means the newest installed one. */
  version?: string | null;
}

/** Kernel parameters appended to the board command line. */
export interface KernelConfig {
  extra_cmdline?: string[];
}

/** Guest memory. */
export interface MemoryConfig {
  /** Multiple of 256. */
  size_mib?: number | null;
}

/** The device's network; absent means Wi-Fi. */
export type NetworkConfig =
  /** A Wi-Fi access point with its own name per device. */
  | {
      mode: "wifi";
      proxy?: ProxyUrl | null;
      /** 1.4: a proxy of the service's list (`lea/1` `proxies.*`, ADR 0049) instead of `proxy`. */
      proxy_id?: ProxyId | null;
    }
  /** A mobile network of a catalog operator: SIM, APN and signal. */
  | {
      /** ISO 3166-1 alpha-2 country of the operator. */
      country: string;
      /** Network generation; absent: the newest the operator offers. */
      generation?: Generation | null;
      mode: "mobile";
      /** The SIM's phone number; absent: a number of the operator's country, kept by the device. */
      number?: string | null;
      /** MCC+MNC of the operator; absent: a random nationwide operator of the country. */
      operator?: string | null;
      proxy?: ProxyUrl | null;
      /** 1.4: a proxy of the service's list (`lea/1` `proxies.*`, ADR 0049) instead of `proxy`. */
      proxy_id?: ProxyId | null;
    }
  /** No network at all. */
  | {
      mode: "none";
    };

/** Optional `lvb/1` devices switched on or off; absent means the profile default. */
export interface OptionalDevices {
  balloon?: boolean | null;
  ethernet?: boolean | null;
  gamepad?: boolean | null;
  pvpanic?: boolean | null;
  sound?: boolean | null;
  uart?: boolean | null;
  /** 1.4: the host's graphics card decodes the videos of apps (ADR 0041). */
  video_decoding?: boolean | null;
  wifi?: boolean | null;
}

/** Power mode of the device. */
export type PowerMode = "performance" | "balanced" | "eco";

/** Usage profile of a device. */
export type Profile =
  /** Weak PCs (6 GB RAM, 3 CPU, no GPU): one device. */
  | "minimal"
  /** Luzarix scenarios, many devices, no window. */
  | "automation"
  /** App testing: full hardware and signals, snapshots, faults. */
  | "testing"
  /** Heavy apps and games (stage B7). */
  | "performance";

/** A proxy of the service's list (UUID). */
export type ProxyId = string;

/**
 * Upstream proxy for all of the device's traffic:
 * `http://`, `socks4://` or `socks5://`, with optional `user:password@`.
 */
export type ProxyUrl = string;

/** When the service starts a device again on its own (ADR 0046). */
export interface RecoveryConfig {
  /** A booted device whose virtual machine ended by a failure (a lost graphics card, a crash). Absent: on. */
  after_failure?: boolean | null;
  /** A booted device that answers nothing for 60 seconds is ended and started again. Absent: off. */
  when_frozen?: boolean | null;
}
