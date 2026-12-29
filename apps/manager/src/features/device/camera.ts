// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What the device window says about the cameras. No imports but types: `node --test` runs it as it is. */

import type { CameraState, Webcam } from "./camera-ipc";

/** An app of the device uses a camera that shows the webcam: the computer's webcam is on. */
export function webcamInUse(state: CameraState | null): boolean {
  return state?.source === "webcam" && (state.back || state.front);
}

/** The webcam is chosen and no app uses a camera yet. */
export function webcamWaits(state: CameraState | null): boolean {
  return state?.source === "webcam" && !webcamInUse(state);
}

/** The side bar button's label. */
export function cameraLabel(state: CameraState | null, unsupported: boolean): string {
  if (unsupported) return "Camera · needs a newer Android image";
  if (state?.problem) return `Camera · ${state.problem}`;
  if (webcamInUse(state)) return "Camera · apps use the webcam";
  if (webcamWaits(state)) return "Camera · the webcam, when an app uses a camera";
  return "Camera";
}

/** The value of the list of sources. `picked` is the webcam chosen in this window: two may have one name. */
export function selectedSource(state: CameraState, webcams: Webcam[], picked: string | null): string {
  if (state.source !== "webcam") return state.source;
  const same = webcams.filter((webcam) => webcam.name === state.name);
  const found = same.find((webcam) => webcam.id === picked) ?? same[0];
  return found ? `webcam:${found.id}` : "webcam";
}
