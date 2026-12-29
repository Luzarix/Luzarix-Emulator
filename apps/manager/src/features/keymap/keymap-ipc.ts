// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands and events of key maps (`src-tauri/src/commands/{keys,keymaps,screen}.rs`). */

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { Touch } from "./machine";

export type KeyNotice =
  | { type: "key"; code: string; down: boolean }
  | { type: "look"; dx: number; dy: number }
  | { type: "released" }
  | { type: "blur" };

export const keymapIpc = {
  load: (packageName: string) => invoke<string | null>("keymap_load", { package: packageName }),
  save: (packageName: string, text: string) => invoke<void>("keymap_save", { package: packageName, text }),
  exportFile: (name: string, text: string) => invoke<boolean>("keymap_export", { name, text }),
  importFile: () => invoke<string | null>("keymap_import"),
  keys: (id: string, keys: string[]) => invoke<void>("keymap_keys", { id, keys }),
  lock: (id: string, locked: boolean) => invoke<void>("keymap_lock", { id, locked }),
  touch: (id: string, events: Touch[]) => invoke<void>("keymap_touch", { id, events }),
  appInFront: (id: string, since?: number) => invoke<{ generation: number; package: string | null }>("app_in_front", { id, since }),
  still: (id: string) => invoke<ArrayBuffer>("screen_still", { id }),
  /** The keys and the mouse the screen surface took, told to this window only. */
  notices: (handler: (notice: KeyNotice) => void) => getCurrentWebviewWindow().listen<KeyNotice>("screen-key", (event) => handler(event.payload)),
};
