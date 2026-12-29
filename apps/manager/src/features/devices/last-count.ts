// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

const KEPT = "lx.devices-count";
/** What a window that has never shown a list prepares room for. */
const UNKNOWN = 3;
/** More do not fit on a screen before the list is there. */
const MOST = 12;

/** How many devices the list had last, so that the page waiting for it already has its form. */
export function lastCount(storage: Pick<Storage, "getItem">): number {
  try {
    const kept = storage.getItem(KEPT);
    const count = kept === null ? UNKNOWN : Number(kept);
    return Number.isInteger(count) && count >= 0 ? Math.min(count, MOST) : UNKNOWN;
  } catch {
    return UNKNOWN;
  }
}

export function keepCount(storage: Pick<Storage, "setItem">, count: number): void {
  try {
    storage.setItem(KEPT, String(count));
  } catch {
    // Without it the page only waits with a usual number of places.
  }
}
