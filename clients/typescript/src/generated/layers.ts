// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { DeviceSelector } from "./devices.js";
import type { Arch } from "./downloads.js";
import type { ImageSelector } from "./images.js";

/** Params of `layers.add`. */
export interface AddParams {
  /** Shown name; absent: the package's own. */
  name?: string | null;
  /** Absolute path of a package archive or folder on this machine (ADR 0012, "Sources"). */
  path: string;
}

/** Payload of `layer.add_progress`, at most twice a second while `layers.add` runs. */
export interface AddProgress {
  /** The `path` of the call. */
  path: string;
  percent: number;
  /**
   * `read`, `build` or `check`; 1.3 `layers.refresh`: `path` is the source layer's id, and `pull` comes first; 1.9
   * `layers.build`: `check`, `read`, `build`.
   */
  stage: string;
}

/** How a recipe installs an app. */
export type AppInstall =
  | "system" | "privileged"
  /** As if the user had installed it. */
  | "user";

/** Params of `layers.build`. */
export interface BuildParams {
  /** The installed image the layer is for; absent: the one the recipe names. */
  image?: ImageSelector | null;
  /** Shown name; absent: the recipe's. */
  name?: string | null;
  /** Absolute path of the folder with `recipe.json` on this machine. */
  path: string;
}

/** Params of `layers.build_cancel`. */
export interface BuildTarget {
  /** The `path` of the running `layers.build`. */
  path: string;
}

/** A layer by its id. */
export type LayerId = string;

/** One layer of the user's library. */
export interface LayerInfo {
  /** When it was added, Unix time in milliseconds. */
  added_at_ms: number;
  /** Privileged permissions the service added to the package's allowlist. */
  added_permissions: number;
  api_level: number;
  /** Architecture and Android API level the package is for; a device uses the layer only with a matching image. */
  arch: Arch;
  /** Devices that use it. */
  devices: number;
  /** `luz-config` names it in `layers`. */
  id: LayerId;
  kind: LayerKind;
  /** The name given to `layers.add`, or the package's own. */
  name: string;
  /** Apps it carries, by package name. */
  packages: string[];
  /** Partitions the layer adds files to (`product`, `system_ext`). */
  partitions: string[];
  /** 1.9: set for a layer made from a recipe (ADR 0033). */
  recipe?: LayerRecipe | null;
  /** Size of the layer image on disk. */
  size_bytes: number;
  source: LayerSource;
}

/** What a layer carries; clients show the limits of `google_services` with it. */
export type LayerKind =
  /** Google's apps (`com.google.android.gms`): not Play Protect certified, no Play Integrity. */
  | "google_services"
  /** Any other system apps and files. */
  | "files";

/** Result of `layers.list`. */
export interface LayerList {
  layers: LayerInfo[];
}

/** What a layer made from a recipe does besides adding files (`LayerInfo.recipe`). */
export interface LayerRecipe {
  /** Id of the image it was made for, when one was named. */
  image?: string | null;
  /** Folders of the image's apps its devices do not have, as `/product/app/Calendar`. */
  removed: string[];
  /** What its devices apply by themselves; not empty: the image needs the feature `layer_setup`. */
  setup: SetupPart[];
}

/** Payload of `layer.removed`. */
export interface LayerRemoved {
  /** Name of the client that deleted it. */
  by: string;
  id: LayerId;
}

/** The package a layer was built from. */
export interface LayerSource {
  /** File or folder name, without the path. */
  name: string;
  /** SHA-256 of the file; absent for a folder. */
  sha256?: string | null;
}

/** Params of the methods that only name a layer. */
export interface LayerTarget {
  layer: LayerId;
}

/** An app of a recipe. */
export interface RecipeApp {
  install: AppInstall;
  package: string;
  version_name: string;
}

/** One refusal or warning about a recipe. */
export interface RecipeNote {
  /** The line of `recipe.json`, from 1. */
  line: number;
  /** The member it is about, as `files[2].to`; empty: the file as a whole. */
  member: string;
  /** The reason for people. */
  message: string;
}

/** Params of `layers.check`. */
export interface RecipeParams {
  /** The installed image to check against; absent: the one the recipe names. */
  image?: ImageSelector | null;
  /** Absolute path of the folder with `recipe.json` on this machine. */
  path: string;
}

/** Result of `layers.check`: what the layer would hold. It can be built when `problems` is empty. */
export interface RecipeReport {
  apps: RecipeApp[];
  /** Number of files besides the apps. */
  files: number;
  /** The recipe's name; empty when its text cannot be read. */
  name: string;
  problems: RecipeNote[];
  /** Folders of the image's apps the device would not have, as `/product/app/Calendar`. */
  removed: string[];
  /** Scripts the device would run as root, as the recipe names them. */
  scripts: string[];
  /** What the device would have to apply by itself: the image needs the feature `layer_setup` for it. */
  setup: SetupPart[];
  /** Size of all files the recipe names. */
  size_bytes: number;
  warnings: RecipeNote[];
}

/**
 * Params of `layers.refresh` (1.3, ADR 0016): a new layer from `layer` and the newer versions of its apps that
 * updated themselves on `device` (running, using the layer).
 */
export interface RefreshParams {
  device: DeviceSelector;
  layer: LayerId;
  /** Shown name of the new layer; absent: the old one's with the day. */
  name?: string | null;
}

/** A part of a recipe that the device applies by itself. */
export type SetupPart =
  | "properties" | "settings" | "scripts"
  /** Apps installed as the user's. */
  | "apps";
