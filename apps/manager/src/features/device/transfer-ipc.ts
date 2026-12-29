// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands and events of dropping files on a device (`src-tauri/src/commands/transfers.rs`). */

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

export interface Installed {
  package: string;
  version_name: string;
  version_code: number;
  updated: boolean;
}

export interface Progress {
  id: string;
  name: string;
  percent: number;
}

/** A drag over the device window, from its web view or from the screen surface above it. */
export type DragNotice = { type: "enter"; paths: string[] } | { type: "leave" } | { type: "drop"; paths: string[] };

export const transfers = {
  pickApps: () => invoke<string[]>("pick_apps"),
  install: (id: string, files: string[], request: string) => invoke<Installed>("install_app", { id, files, request }),
  put: (id: string, file: string, request: string) => invoke<{ name: string }>("put_file", { id, file, request }),
  cancel: (id: string, request: string) => invoke<void>("cancel_transfer", { id, request }),
  progress: (handler: (progress: Progress) => void) =>
    getCurrentWebviewWindow().listen<Progress>("transfer-progress", (event) => handler(event.payload)),
  /** Both places a drag can be over; returns how to stop listening. */
  drags: (handler: (notice: DragNotice) => void) => {
    const listening = [
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (payload.type !== "over") handler(payload);
      }),
      getCurrentWebviewWindow().listen<DragNotice>("screen-drop", (event) => handler(event.payload)),
    ];
    return () => listening.forEach((promise) => void promise.then((stop) => stop()));
  },
};
