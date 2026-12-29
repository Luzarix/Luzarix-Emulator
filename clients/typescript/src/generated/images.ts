// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { Arch } from "./downloads.js";

/** How the test boot of an imported image went (ADR 0013). */
export interface BootCheck {
  boot_ms?: number | null;
  /** Android came up on the board. */
  boots: boolean;
  /** When it was checked, Unix time in milliseconds. */
  checked_at_ms: number;
  /** Why it did not boot. */
  error?: string | null;
  /** The last boot stage reached (`docs/lvmp.md`, `vm.boot_progress`). */
  stage?: string | null;
}

/** One installed image. */
export interface ImageInfo {
  /** Android release (`17`). */
  android: string;
  api_level: number;
  arch: Arch;
  /** 1.1: the test boot of an imported image (ADR 0013); absent when it was not checked. */
  check?: BootCheck | null;
  description: string;
  /** Devices that boot this image. */
  devices: number;
  /**
   * 1.1: what the image's own software supports (`docs/packs.md`); `layers`: it mounts a device's layers. Of an
   * image with `made_of`, `agent` says that the agent is in it.
   */
  features?: string[];
  /** Image id (`android-17-x86_64-luz`); `luz-config` names it in `image.id`. */
  id: string;
  /** When it was installed, Unix time in milliseconds. */
  installed_at_ms: number;
  /** 1.9: the parts of an image put together from a system image and an installed one (ADR 0047); absent for others. */
  made_of?: MadeOf | null;
  /** 1.9: the image's prepared disk (`images.prepare`, ADR 0029); absent without one. */
  prepared?: PreparedDisk | null;
  /** Size on disk. */
  size_bytes: number;
  source: ImageSource;
  /** What the image carries beyond AOSP (`luz` for ours, the importer's words for an imported one). */
  variant: string;
  version: string;
  /** Wallpaper variants the image offers (`luz-config` `wallpaper`). */
  wallpapers?: string[];
}

/** Result of `images.list`. */
export interface ImageList {
  images: ImageInfo[];
}

/** Payload of `image.removed`. */
export interface ImageRemoved {
  /** Name of the client that deleted it. */
  by: string;
  id: string;
  version: string;
}

/** An image by its id (newest installed version) or `id@version`. */
export type ImageSelector = string;

/** Where an image came from. */
export type ImageSource =
  /** Luzarix's catalog: a signed manifest and SHA-256 of every file. */
  | "catalog"
  /** Imported by the user (`images.import`): the user's own build or a compatible image. */
  | "imported";

/** Params of the methods that only name an image. */
export interface ImageTarget {
  image: ImageSelector;
}

/** Params of `images.import`; the accepted layouts: ADR 0013, and ADR 0047 for a system image. */
export interface ImportParams {
  /**
   * 1.9: `path` is a system image alone (a Generic System Image), raw or sparse, also packed in `gz` or in a `zip`;
   * the result has its system and the kernel, ramdisks and vendor part of this installed image.
   */
  base?: ImageSelector | null;
  /** 1.1: boot the image once on a throwaway device and keep the report (`ImageInfo.check`); default `true`. */
  check_boot?: boolean | null;
  /** Id to install it under; absent: derived from the image's own properties. */
  id?: string | null;
  /** Absolute path of an image folder or archive on this machine; with `base`, of a system image. */
  path: string;
}

/** Payload of `image.import_progress`, at most twice a second while an import runs. */
export interface ImportProgress {
  /** The `path` of the import. */
  path: string;
  percent: number;
  /** `check`, `copy`, `index`; 1.1: `boot`; 1.9: `unpack` before them, for a packed system image. */
  stage: string;
}

/** 1.9: a user's system image over the board of an installed image (ADR 0047). */
export interface MadeOf {
  /** Id of the image whose kernel, ramdisks and vendor part it has; that image cannot be deleted before this one. */
  base: string;
  base_version: string;
  /** The build id the system states (`ro.build.id`). */
  build: string;
  /** What works differently or not at all, in sentences for the user. */
  notes?: string[];
  /** Name of the user's file. */
  system: string;
}

/** Params of `images.prepare` (1.9, ADR 0029). */
export interface PrepareParams {
  /** Prepare it anew when it already is; without it a prepared image is returned as it is. */
  again?: boolean;
  image: ImageSelector;
}

/** Payload of `image.prepare_progress` (1.9), at most twice a second and on every stage change. */
export interface PrepareProgress {
  /** Image id. */
  image: string;
  /** Of the stage. */
  percent: number;
  /**
   * `boot`: Android's first start; `settle`: its work after the start; `stop`: it powers off; `keep`: the disk is
   * put away.
   */
  stage: string;
  version: string;
}

/** 1.9: a disk of the image on which Android already did the work of its first start (ADR 0029). */
export interface PreparedDisk {
  /** Unix time in milliseconds. */
  prepared_at_ms: number;
  /** What it takes on the disk; a device made from it takes as much more. */
  size_bytes: number;
}

/** Params of `images.pull`. */
export interface PullImageParams {
  /** Image id of the catalog (`android-17-x86_64-luz`). */
  image: string;
  /** A version the newest catalog lists; absent: its newest. */
  version?: string | null;
}
