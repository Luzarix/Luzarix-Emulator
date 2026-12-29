// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What a proxy of the list is called and how it is, in words. No imports but types: `node --test` runs it as it is. */

import type { Network } from "@/shared/lib/ipc";
import { isHomeLike } from "./home-like.ts";
import type { Proxy, ProxyCheck, ProxyKind } from "./proxies-ipc";

export const KINDS: Record<ProxyKind, string> = { http: "HTTP", socks5: "SOCKS5", socks4: "SOCKS4" };

/** `problem`: no device can use it; `failed`: its last check found that it does not work. */
export type ProxyState = "problem" | "failed" | "working" | "unchecked";

export function stateOf(proxy: Pick<Proxy, "problem" | "last_check">): ProxyState {
  if (proxy.problem) return "problem";
  if (!proxy.last_check) return "unchecked";
  return proxy.last_check.ok ? "working" : "failed";
}

export const addressOf = (proxy: Pick<Proxy, "host" | "port">) => `${proxy.host}:${proxy.port}`;

/** Its name; without one, its address. */
export const titleOf = (proxy: Pick<Proxy, "name" | "host" | "port">) => proxy.name || addressOf(proxy);

/** `Phone 1, Phone 2 and 3 more`. */
export function namesOf(devices: readonly { name: string }[], most = 3): string {
  const names = devices.map((device) => device.name);
  const shown = names.length > most ? [...names.slice(0, most - 1), `${names.length - most + 1} more`] : names;
  return shown.length < 2 ? (shown[0] ?? "") : `${shown.slice(0, -1).join(", ")} and ${shown.at(-1)}`;
}

let regions: Intl.DisplayNames | undefined;

/** `DE` → `Germany`; the code when it has no name. */
export function countryName(code: string): string {
  try {
    regions ??= new Intl.DisplayNames("en", { type: "region" });
    return regions.of(code) ?? code;
  } catch {
    return code;
  }
}

/** Where the internet sees it: `Helsinki, Finland`, or the country alone, else that it is not known. */
export function placeOf(check: ProxyCheck): string {
  if (!check.country) return check.city ?? "Country unknown";
  const country = countryName(check.country);
  return check.city && check.city !== country ? `${check.city}, ${country}` : country;
}

/** Whether it carries UDP; `undefined`: only a check can tell. */
export function carriesUdp(proxy: Pick<Proxy, "kind" | "last_check">): boolean | undefined {
  if (proxy.kind !== "socks5") return false;
  return proxy.last_check?.ok ? proxy.last_check.udp : undefined;
}

export const failureOf = (check: ProxyCheck) => capital(check.error || "it does not answer");

/** For a narrow place: "Nothing accepts connections at h:1", without the "(connection refused)" at the end. */
export const withoutDetail = (failure: string) => failure.replace(/ \([^()]*\)$/, "");

const capital = (text: string) => (text ? text[0].toUpperCase() + text.slice(1) : text);

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** When something was, as people say it. */
export function ago(ms: number, now: number): string {
  const past = Math.max(0, now - ms);
  if (past < MINUTE) return "just now";
  if (past < HOUR) return `${Math.floor(past / MINUTE)} min ago`;
  if (past < DAY) return `${Math.floor(past / HOUR)} h ago`;
  const days = Math.floor(past / DAY);
  if (days < 30) return days === 1 ? "yesterday" : `${days} days ago`;
  return new Date(ms).toLocaleDateString("en", { day: "numeric", month: "short", year: "numeric" });
}

/** One line about it in a list to choose from. */
export function choiceLine(proxy: Proxy): string {
  const { last_check: check, problem } = proxy;
  if (problem) return "Its password cannot be read";
  if (!check) return "Not checked yet";
  if (!check.ok) return `Did not work: ${check.error || "no answer"}`;
  const parts = [placeOf(check), check.latency_ms !== undefined && `${check.latency_ms} ms`, isHomeLike(check) ? "home-like" : carriesUdp(proxy) === false && "TCP only"];
  return parts.filter(Boolean).join(" · ");
}

/** `country`: where it comes out, for its flag. */
export interface CardWord {
  word: string;
  country?: string;
  title: string;
  warn: boolean;
}

/** How a device's card says it beside the network: the city its proxy comes out in, else the country. `find` is `null`
 *  while the list is not known. */
export function cardWord(network: Network, find: ((id: string) => Proxy | undefined) | null): CardWord | null {
  if (network.mode === "none") return null;
  if (network.proxy) return { word: "Proxy", title: `Through ${network.proxy}`, warn: false };
  if (!network.proxy_id) return null;
  if (!find) return { word: "Proxy", title: "Through a proxy of the list", warn: false };
  const proxy = find(network.proxy_id);
  if (!proxy) return { word: "Proxy missing", title: "Its proxy is not in the list: the device does not start", warn: true };
  const state = stateOf(proxy);
  const title = `Through ${titleOf(proxy)} · ${choiceLine(proxy)}`;
  if (state === "failed" || state === "problem") return { word: "Proxy failed", title, warn: true };
  const { city, country } = proxy.last_check ?? {};
  return country ? { word: city ?? countryName(country), country, title, warn: false } : { word: "Proxy", title, warn: false };
}

/** What the change of the exit address brought. */
export function rotatedText(before: ProxyCheck | undefined, after: ProxyCheck): string {
  if (!after.ok) return `The address was changed, but the proxy does not work now: ${after.error || "no answer"}`;
  if (!after.exit_ip) return "The provider changed the exit address";
  if (before?.exit_ip === after.exit_ip) return `The provider gave the same exit address again: ${after.exit_ip}`;
  return `The exit address is now ${after.exit_ip}${after.country ? ` (${countryName(after.country)})` : ""}`;
}
