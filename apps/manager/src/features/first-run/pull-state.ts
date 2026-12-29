// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Where each item of a first run stands. No imports but types: `node --test` runs it as it is. */

import type { CatalogItem, DownloadError, PullProgress } from "@/shared/lib/ipc";

export type ItemState =
  | { status: "waiting" }
  /** `progress` is null until the service reports; `elsewhere`: another program or an earlier window started it. */
  | { status: "pulling"; progress: PullProgress | null; elsewhere: boolean }
  | { status: "done" }
  | { status: "cancelled" }
  | { status: "failed"; message: string; address: string | null };

/** By `<id>@<version>`; an item that is not there is waiting. */
export type PullStates = Record<string, ItemState>;

export type PullAction =
  | { type: "started"; item: string }
  | { type: "progress"; progress: PullProgress }
  | { type: "done"; item: string }
  | { type: "failed"; item: string; error: DownloadError };

export function itemName(item: CatalogItem): string {
  return `${item.id}@${item.version}`;
}

export function reduce(states: PullStates, action: PullAction): PullStates {
  switch (action.type) {
    case "started":
      return { ...states, [action.item]: { status: "pulling", progress: null, elsewhere: false } };
    case "progress": {
      const { item, stage, percent } = action.progress;
      // The last event of a pull: it is all that tells the end of one this window did not start.
      if (stage === "install" && percent === 100) return { ...states, [item]: { status: "done" } };
      const current = states[item];
      // A report that arrives after the pull's own answer changes nothing.
      if (current?.status === "done" || current?.status === "failed" || current?.status === "cancelled") return states;
      const elsewhere = current?.status === "pulling" ? current.elsewhere : true;
      return { ...states, [item]: { status: "pulling", progress: action.progress, elsewhere } };
    }
    case "done":
      return { ...states, [action.item]: { status: "done" } };
    case "failed": {
      const { kind, message, address } = action.error;
      if (kind === "cancelled") return { ...states, [action.item]: { status: "cancelled" } };
      if (kind === "busy") return { ...states, [action.item]: { status: "pulling", progress: null, elsewhere: true } };
      return { ...states, [action.item]: { status: "failed", message, address } };
    }
  }
}

/** What "Download" still has to pull, in the order given. */
export function remaining(items: CatalogItem[], states: PullStates): CatalogItem[] {
  return items.filter((item) => states[itemName(item)]?.status !== "done");
}

export function isPulling(states: PullStates): boolean {
  return Object.values(states).some((state) => state.status === "pulling");
}
