// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands and the event of a device's cameras (`src-tauri/src/commands/camera.rs`). */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type CameraSource = "test_picture" | "webcam" | "image" | "video";

/** `camera.status` of LVMP. */
export interface CameraState {
  ready: boolean;
  /** An app uses this camera. */
  back: boolean;
  front: boolean;
  source: CameraSource;
  /** The webcam or the file. */
  name?: string | null;
  /** Why the source shows nothing now. */
  problem?: string | null;
}

export interface Webcam {
  id: string;
  name: string;
}

export interface CameraChoice {
  webcam?: string;
  path?: string;
  repeat?: boolean;
}

export const cameraIpc = {
  webcams: (id: string) => invoke<{ webcams: Webcam[] }>("camera_webcams", { id }),
  setSource: (id: string, source: CameraSource, choice: CameraChoice = {}) =>
    invoke<CameraState>("camera_source", { id, source, webcam: choice.webcam, path: choice.path, repeat: choice.repeat ?? false }),
  pickFile: (video: boolean) => invoke<string | null>("pick_camera_file", { video }),
  changed: (handler: (event: { id: string; state: CameraState | null; unsupported: boolean }) => void) =>
    listen<{ id: string; state: CameraState | null; unsupported: boolean }>("device-camera", (event) => handler(event.payload)),
};
