// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands of the user's own images (`src-tauri/src/commands/recipes.rs`, `docs/recipe.md`). */

import { invoke } from "@tauri-apps/api/core";
import type { Layer } from "@/shared/lib/ipc";

/** A refusal or warning about a recipe. */
export interface RecipeNote {
  line: number;
  /** As `files[2].to`; empty: the file as a whole. */
  member: string;
  message: string;
}

/** What `layers.check` says: the layer can be built when `problems` is empty. */
export interface RecipeReport {
  name: string;
  problems: RecipeNote[];
  warnings: RecipeNote[];
  apps: { package: string; version_name: string; install: "system" | "privileged" | "user" }[];
  files: number;
  removed: string[];
  scripts: string[];
  setup: string[];
  size_bytes: number;
}

export interface RecipeError {
  kind: string;
  message: string;
  detail?: string | null;
}

export const recipes = {
  pickFolder: (empty: boolean) => invoke<string | null>("pick_recipe_folder", { empty }),
  create: (folder: string) => invoke<void>("new_recipe", { folder }),
  check: (path: string, image: string | null) => invoke<RecipeReport>("check_recipe", { path, image }),
  build: (path: string, name: string | null, image: string | null) => invoke<Layer>("build_recipe", { path, name, image }),
  cancel: (path: string) => invoke<void>("cancel_recipe", { path }),
};
