// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The service's list of proxies (`proxies.*`, ADR 0049). Passwords and rotation links go in and never come out. */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ProxyKind = "http" | "socks5" | "socks4";

/** `linux` is Android too. */
export type ExitSystem = "linux" | "windows" | "apple";

/** What a check found; a proxy that does not work is a result, not an error of the call. */
export interface ProxyCheck {
  ok: boolean;
  checked_at_ms: number;
  latency_ms?: number;
  /** The address the internet sees; absent although `ok`: it could not be learnt. */
  exit_ip?: string;
  country?: string;
  city?: string;
  /** Of the place the exit address is in (`Europe/Helsinki`). */
  time_zone?: string;
  /** Whose network the exit address belongs to (`AS64500 Example Networks`). */
  network?: string;
  /** What opens the connections at the exit, by the way they begin. */
  system?: ExitSystem;
  /** The exit address changes by itself: the shortest time, in seconds, that one lasted; 0: another for every connection. */
  exit_lasts_s?: number;
  /** It carries UDP; without it the device's UDP is dropped, never sent around the proxy. */
  udp: boolean;
  error?: string;
}

export interface Proxy {
  id: string;
  name?: string;
  kind: ProxyKind;
  host: string;
  port: number;
  username?: string;
  has_password: boolean;
  can_rotate: boolean;
  devices: string[];
  last_check?: ProxyCheck;
  /** Why no device can use it: its password was sealed by another user or on another computer. */
  problem?: string;
}

export interface SkippedLine {
  /** From 1. */
  line: number;
  reason: string;
  /** The proxy of the list with the same address and user, when that is the reason. */
  listed?: string;
}

export interface ImportedProxies {
  added: Proxy[];
  skipped: SkippedLine[];
}

/** What is absent stays; an empty name or link takes it away. */
export interface ProxyChange {
  proxy: string;
  url?: string;
  name?: string;
  rotate_url?: string;
}

export const proxiesIpc = {
  /** `null`: the service is older than the list. */
  list: () => invoke<Proxy[] | null>("proxies_list"),
  add: (url: string) => invoke<Proxy>("proxies_add", { url }),
  /** One proxy per line; `kind` is for the lines that name none. */
  importLines: (text: string, kind: ProxyKind) => invoke<ImportedProxies>("proxies_import", { lines: { text, kind } }),
  update: (change: ProxyChange) => invoke<Proxy>("proxies_update", { change }),
  /** `detach`: also when stopped devices use it; they connect directly from then on. */
  remove: (proxy: string, detach: boolean) => invoke<void>("proxies_delete", { proxy, detach }),
  /** `service` is asked for the exit address (`check-service.ts`); empty: one that answers. */
  check: (proxy: string, service: string) => invoke<ProxyCheck>("proxies_check", { proxy, service: service || undefined }),
  /** A proxy that is not in the list; nothing is kept. */
  checkUrl: (url: string, service: string) => invoke<ProxyCheck>("proxies_check_url", { url, service: service || undefined }),
  rotate: (proxy: string, service: string) => invoke<ProxyCheck>("proxies_rotate", { proxy, service: service || undefined }),
};

/** The list or a check in it changed, from any program. */
export const onProxiesChanged = (handler: () => void): Promise<UnlistenFn> => listen("proxies-changed", () => handler());
