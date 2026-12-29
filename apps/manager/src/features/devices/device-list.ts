// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The devices as a whole when there are many: their states, finding one, choosing several. No imports but types:
 *  `node --test` runs it as it is. */

import type { Device } from "@/shared/lib/ipc";
import { hasFailed } from "./summary.ts";

/** What the page is narrowed to. A device that is just turning off is among all of them only. */
export type Group = "all" | "running" | "starting" | "asleep" | "stopped" | "failed";

export const GROUPS: { value: Group; label: string }[] = [
  { value: "all", label: "All" },
  { value: "running", label: "Running" },
  { value: "starting", label: "Starting" },
  { value: "asleep", label: "Asleep" },
  { value: "stopped", label: "Stopped" },
  { value: "failed", label: "Failed" },
];

type Stated = Pick<Device, "status" | "suspended">;

export function groupOf({ status, suspended }: Stated): Group {
  if (status.state === "running") return "running";
  if (status.state === "starting" || status.state === "booting") return "starting";
  if (status.state === "stopping") return "all";
  return suspended ? "asleep" : hasFailed(status) ? "failed" : "stopped";
}

export const inGroup = (device: Stated, group: Group) => group === "all" || groupOf(device) === group;

/** The states to choose from: those some device is in, and the chosen one; with how many of the `found` are in each. */
export function groupsOf(devices: readonly Stated[], found: readonly Stated[], chosen: Group): { value: Group; label: string; count: number }[] {
  return GROUPS.filter(({ value }) => value === "all" || value === chosen || devices.some((device) => inGroup(device, value))).map((group) => ({
    ...group,
    count: found.filter((device) => inGroup(device, group.value)).length,
  }));
}

/** What the search looks through, in lower case. `system`: its image as people know it. */
export function searchText(device: Pick<Device, "name" | "image" | "network" | "creator"> & Stated, system: string): string {
  const { network } = device;
  const net = network.mode === "none" ? "offline" : network.mode === "wifi" ? "wi-fi" : `mobile ${network.country} ${network.generation}`;
  const group = GROUPS.find(({ value }) => value === groupOf(device));
  return `${device.name} ${system} ${device.image} ${net} ${group && group.value !== "all" ? group.label : ""} ${device.creator}`.toLowerCase();
}

/** Every word has to be somewhere. */
export const matches = (text: string, search: string) =>
  search
    .toLowerCase()
    .split(/\s+/)
    .every((word) => text.includes(word));

/** The devices chosen for an action, and the one chosen last: a range begins there. */
export interface Selection {
  chosen: ReadonlySet<string>;
  last: string | null;
}

export const NOTHING: Selection = { chosen: new Set(), last: null };

export function toggled({ chosen }: Selection, id: string): Selection {
  const next = new Set(chosen);
  if (!next.delete(id)) next.add(id);
  return { chosen: next, last: id };
}

/** Everything between the one chosen last and this one, as the page shows them; without a last one, this one alone. */
export function ranged(selection: Selection, shown: readonly string[], id: string): Selection {
  const from = selection.last === null ? -1 : shown.indexOf(selection.last);
  const to = shown.indexOf(id);
  if (from < 0 || to < 0) return toggled(selection, id);
  const between = shown.slice(Math.min(from, to), Math.max(from, to) + 1);
  return { chosen: new Set([...selection.chosen, ...between]), last: id };
}

/** Only what is on the page stays chosen: nothing is done with a device that nobody sees. */
export function onlyShown(selection: Selection, shown: readonly string[]): Selection {
  const chosen = shown.filter((id) => selection.chosen.has(id));
  return chosen.length === selection.chosen.size ? selection : { chosen: new Set(chosen), last: selection.last };
}
