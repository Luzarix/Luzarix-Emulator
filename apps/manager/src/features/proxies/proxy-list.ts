// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The list as a whole: counting, finding, ordering. No imports but types: `node --test` runs it as it is. */

import type { Device } from "@/shared/lib/ipc";
import type { Proxy } from "./proxies-ipc";
import { isHomeLike, SYSTEMS } from "./home-like.ts";
import { countryName, KINDS, stateOf, titleOf, type ProxyState } from "./proxy-view.ts";

/** The devices that name each proxy, from the device list: it is live, and knows their names and states. */
export function usersOf<T extends Pick<Device, "network">>(devices: readonly T[]): Map<string, T[]> {
  const users = new Map<string, T[]>();
  for (const device of devices) {
    const id = device.network.mode === "none" ? undefined : device.network.proxy_id;
    if (!id) continue;
    const own = users.get(id);
    if (own) own.push(device);
    else users.set(id, [device]);
  }
  return users;
}

export function countProxies(proxies: readonly Proxy[]): Record<ProxyState, number> & { all: number } {
  const counts = { problem: 0, failed: 0, working: 0, unchecked: 0, all: proxies.length };
  for (const proxy of proxies) counts[stateOf(proxy)] += 1;
  return counts;
}

/** What the list is narrowed to. A proxy that is not checked yet is among all of them only. */
export type Group = "all" | "working" | "home" | "failed";

export const GROUPS: { value: Group; label: string }[] = [
  { value: "all", label: "All" },
  { value: "working", label: "Working" },
  { value: "home", label: "Home-like" },
  { value: "failed", label: "Not working" },
];

export function inGroup(proxy: Proxy, group: Group): boolean {
  const state = stateOf(proxy);
  if (group === "home") return state === "working" && isHomeLike(proxy.last_check);
  if (group === "failed") return state === "failed" || state === "problem";
  return group === "all" || state === group;
}

/** How many of these are in each group. */
export function countGroups(proxies: readonly Proxy[]): Record<Group, number> {
  const counts = { all: 0, working: 0, home: 0, failed: 0 };
  for (const { value } of GROUPS) counts[value] = proxies.filter((proxy) => inGroup(proxy, value)).length;
  return counts;
}

const STATE_WORDS: Record<ProxyState, string> = { problem: "problem", failed: "failed", working: "working", unchecked: "not checked" };

/** What the search looks through, in lower case. */
export function searchText(proxy: Proxy, devices: readonly { name: string }[] = []): string {
  const check = proxy.last_check;
  const country = check?.country ? `${check.country} ${countryName(check.country)}` : "";
  const exit = `${check?.exit_ip ?? ""} ${check?.city ?? ""} ${country} ${check?.network ?? ""} ${check?.system ? SYSTEMS[check.system] : ""}`;
  const own = `${proxy.name ?? ""} ${proxy.host}:${proxy.port} ${proxy.username ?? ""} ${KINDS[proxy.kind]}`;
  return `${own} ${exit} ${STATE_WORDS[stateOf(proxy)]} ${devices.map((device) => device.name).join(" ")}`.toLowerCase();
}

/** Every word has to be somewhere: `germany socks5`. */
export function matches(text: string, search: string): boolean {
  return search
    .toLowerCase()
    .split(/\s+/)
    .every((word) => text.includes(word));
}

export type Order = "added" | "name" | "country" | "speed" | "failed";

export const ORDERS: { value: Order; label: string }[] = [
  { value: "added", label: "As added" },
  { value: "name", label: "By name" },
  { value: "country", label: "By country" },
  { value: "speed", label: "Fastest first" },
  { value: "failed", label: "Failed first" },
];

const words = new Intl.Collator("en", { numeric: true, sensitivity: "base" });
const FAILED_RANK: Record<ProxyState, number> = { failed: 0, problem: 0, unchecked: 1, working: 2 };

const COMPARE: Record<Exclude<Order, "added">, (a: Proxy, b: Proxy) => number> = {
  name: (a, b) => words.compare(titleOf(a), titleOf(b)),
  country: (a, b) => {
    const [first, second] = [a, b].map((proxy) => proxy.last_check?.country);
    // Those without a country come last.
    if (!first || !second) return Number(!first) - Number(!second);
    return words.compare(countryName(first), countryName(second));
  },
  speed: (a, b) => speed(a) - speed(b),
  failed: (a, b) => FAILED_RANK[stateOf(a)] - FAILED_RANK[stateOf(b)],
};

const speed = (proxy: Proxy) => (stateOf(proxy) === "working" ? (proxy.last_check?.latency_ms ?? 1e8) : 1e9);

/** A copy in the order; what is equal stays as it was added. */
export function ordered(proxies: readonly Proxy[], order: Order): Proxy[] {
  return order === "added" ? [...proxies] : [...proxies].sort(COMPARE[order]);
}

/** The new list with the old objects where nothing changed: only rows that say something else are drawn again. */
export function keepSame(old: readonly Proxy[], next: readonly Proxy[]): Proxy[] {
  const known = new Map(old.map((proxy) => [proxy.id, proxy]));
  return next.map((proxy) => {
    const before = known.get(proxy.id);
    return before && JSON.stringify(before) === JSON.stringify(proxy) ? before : proxy;
  });
}
