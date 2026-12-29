// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Device } from "@/shared/lib/ipc";

/** What the user reads for each stage of a device's start (the runtime's `vm.boot_progress` stages). */
const STAGE_TITLES: Record<string, string> = {
  vm: "Starting the virtual machine",
  kernel: "Loading the kernel",
  init: "Mounting the system",
  system: "Starting system services",
  zygote: "Starting the Android runtime",
  graphics: "Starting graphics",
  framework: "Starting Android",
  completed: "Almost ready",
};

export interface StartView {
  /** 0–100, or null while it cannot be told yet. */
  percent: number | null;
  title: string;
}

/** Where a starting device is, for the progress bars of the manager and of the device window. */
export function startView(device: Device): StartView {
  const { state, progress, restart } = device.status;
  if (state === "starting" && restart) return { percent: 1, title: `Restarting after a graphics card reset (${restart.attempt} of ${restart.of})` };
  if (state === "starting") return { percent: 1, title: "Preparing the device" };
  if (state === "running") return { percent: 100, title: "Opening the screen" };
  if (state === "stopping") return { percent: null, title: "Turning off" };
  if (progress) return { percent: progress.percent, title: STAGE_TITLES[progress.stage] ?? "Starting Android" };
  return { percent: 2, title: STAGE_TITLES.vm };
}
