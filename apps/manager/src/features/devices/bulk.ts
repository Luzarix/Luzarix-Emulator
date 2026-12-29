// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** One thing done with several devices: which of them can take it, and what came of it in words. No imports but types:
 *  `node --test` runs it as it is. */

import type { Device } from "@/shared/lib/ipc";

export type BulkAction = "start" | "sleep" | "stop" | "delete";

/** Whether a device takes an action now. `busy`: it is being put to sleep or saved. */
export function canTake(action: BulkAction, device: Pick<Device, "status" | "image_found">, busy: boolean): boolean {
  const { state } = device.status;
  if (busy) return false;
  if (action === "start") return state === "stopped" && device.image_found;
  if (action === "sleep") return state === "running";
  if (action === "stop") return state === "starting" || state === "booting" || state === "running";
  return state === "stopped";
}

/** Said of the button while no chosen device takes the action. */
export const NONE_TAKES: Record<BulkAction, string> = {
  start: "None of them can start now",
  sleep: "None of them is running",
  stop: "None of them is on",
  delete: "Turn them off first",
};

/** While it goes on: `Starting 2 of 5`. */
export const DOING: Record<BulkAction, string> = { start: "Starting", sleep: "Putting to sleep", stop: "Turning off", delete: "Deleting" };

export interface BulkResult {
  done: number;
  refused: { name: string; why: string }[];
  /** Not begun: the person stopped it. */
  left: number;
}

const DONE: Record<BulkAction, (count: string) => string> = {
  start: (count) => `${count} started`,
  sleep: (count) => `${count} went to sleep`,
  stop: (count) => `${count} turning off`,
  delete: (count) => `${count} deleted`,
};

/** `5 started, 1 refused`, and a line for each refusal. */
export function resultText(action: BulkAction, { done, refused, left }: BulkResult): string {
  const head = [DONE[action](done === 0 ? "None" : String(done)), refused.length > 0 && `${refused.length} refused`, left > 0 && `${left} not begun`].filter(Boolean).join(", ");
  if (refused.length === 0) return head;
  const lines = refused.map(({ name, why }) => `${name}: ${why}`);
  const shown = lines.length > 4 ? [...lines.slice(0, 3), `and ${lines.length - 3} more`] : lines;
  return `${head}\n${shown.join("\n")}`;
}
