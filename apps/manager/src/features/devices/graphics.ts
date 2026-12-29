// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { DeviceGraphics, HostCheck } from "@/shared/lib/ipc";

/** What `Automatic` gives on this computer, one line under the graphics choice (ADR 0018). */
export function hostGraphicsLine(check: HostCheck | null): string | undefined {
  if (!check) return undefined;
  const { gpu } = check;
  const chosen = gpu.chosen !== undefined ? gpu.gpus[gpu.chosen] : undefined;
  switch (gpu.tier) {
    case "vulkan":
      return chosen ? `Automatic draws on ${chosen.name}.` : undefined;
    case "compat":
      return `Automatic draws on the processor: ${gpu.reason}. Updating the graphics driver may help.`;
    default:
      return `Automatic draws on the processor: ${gpu.reason}.`;
  }
}

/** `Graphics card` / `Processor` for a device that reported how it draws. */
export function graphicsLabel(graphics: DeviceGraphics | undefined): string | undefined {
  if (!graphics) return undefined;
  return graphics.mode === "gpu" ? "GPU" : "CPU graphics";
}
