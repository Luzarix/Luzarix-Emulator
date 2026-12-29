// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Sleep and snapshots (ADR 0040): what can be asked for and what is said. No imports but types: `node --test` runs it. */

export type SavedStep = "suspend" | "save" | "load" | "delete";

const STEPS: Record<SavedStep, string> = {
  suspend: "Going to sleep…",
  save: "Saving the snapshot…",
  load: "Loading the snapshot…",
  delete: "Deleting the snapshot…",
};

export const stepText = (step: SavedStep): string => STEPS[step];

/** The snapshot names the service takes. */
export function nameProblem(name: string): string | null {
  return /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(name) ? null : "Up to 64 letters, digits, dots, dashes and underscores, beginning with a letter or digit.";
}

/** The first free `snapshot-N`. */
export function freeName(taken: readonly string[]): string {
  let number = taken.length + 1;
  while (taken.includes(`snapshot-${number}`)) number += 1;
  return `snapshot-${number}`;
}

/** What is said about a start that could not go on from its saved state, or `null`. */
export function refusedStart(device: { name: string; status: { state: string }; restored?: { refused?: string } | null }): string | null {
  const reason = device.restored?.refused;
  return reason && device.status.state !== "stopped" ? `${device.name}: Android was started anew: ${reason}` : null;
}
