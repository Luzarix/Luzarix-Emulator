// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Words about the devices as a whole and the image of one. No imports but types: `node --test` runs it as it is. */

import type { Device, DeviceState, Image, StateReport } from "@/shared/lib/ipc";

export interface Counts {
  running: number;
  /** On the way to running. */
  starting: number;
  asleep: number;
  all: number;
}

export function countDevices(devices: readonly Pick<Device, "status" | "suspended">[]): Counts {
  const count = (...states: DeviceState[]) => devices.filter((device) => states.includes(device.status.state)).length;
  const asleep = devices.filter((device) => device.status.state === "stopped" && device.suspended).length;
  return { running: count("running"), starting: count("starting", "booting"), asleep, all: devices.length };
}

/** `Android 17`; with the image's version where another installed image is the same Android. The id when it is not
 *  installed: nothing else is known of it then. */
export function imageName(id: string, images: readonly Pick<Image, "id" | "android" | "version">[]): string {
  const image = images.find((item) => item.id === id);
  if (!image) return id;
  const twins = images.some((item) => item.id !== id && item.android === image.android);
  return twins ? `Android ${image.android} · ${image.version}` : `Android ${image.android}`;
}

/** It is off because it ended on its own or could not start; the next start clears it. */
export function hasFailed(status: StateReport): boolean {
  return status.state === "stopped" && (status.cause !== null || status.error !== null);
}
