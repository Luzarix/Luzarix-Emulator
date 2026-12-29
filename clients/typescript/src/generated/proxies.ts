// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { ProxyId, ProxyUrl } from "./config.js";

/** Params of `proxies.add`. */
export interface AddProxyParams {
  name?: ProxyName | null;
  rotate_url?: RotateUrl | null;
  url: ProxyUrl;
}

/** Params of `proxies.check`: exactly one of `proxy` and `url`. */
export interface CheckProxyParams {
  /** One of the list; the result is kept as its `last_check`. */
  proxy?: ProxyId | null;
  /** Tells the exit address, and by that whether the proxy works; absent: Cloudflare, or Google when it is not reached. */
  service?: CheckService | null;
  /** One that is not in the list; nothing is kept. */
  url?: ProxyUrl | null;
}

/**
 * A service that answers with the address of its caller: as text, in the lines of Cloudflare's trace or as an object with
 * the member `ip`.
 */
export type CheckService = string;

/** Params of `proxies.delete`. */
export interface DeleteProxyParams {
  /** Also when stopped devices use it: from then on they connect directly. */
  detach?: boolean;
  proxy: ProxyId;
}

/** Where an exit address is, as far as the maps of addresses know. */
export interface ExitLocation {
  latitude: number;
  longitude: number;
}

/** The family of a system, told by the order of the options in its TCP handshake. */
export type ExitSystem =
  | "windows"
  /** Linux, and so Android. */
  | "linux"
  /** macOS and iOS. */
  | "apple";

/**
 * Params of `proxies.import`: one proxy per line, as `kind://[user:password@]host:port`, `host:port`,
 * `host:port:user:password` or `user:password@host:port`. Empty lines and lines that begin with `#` are left out.
 */
export interface ImportProxiesParams {
  /** Kind of the lines that name none; absent: `http`. */
  kind?: ProxyKind | null;
  text: string;
}

/** Result of `proxies.import`. */
export interface ImportedProxies {
  added: ProxyInfo[];
  /** The other lines, by number. */
  skipped: SkippedLine[];
}

/** What a check found. A proxy that does not work is a result, not an error of the call. */
export interface ProxyCheck {
  checked_at_ms: number;
  /** City of `exit_ip`, in English. This and what follows is known as far as services told it (ADR 0052). */
  city?: string | null;
  /** ISO 3166-1 alpha-2 country of `exit_ip`. */
  country?: string | null;
  /** Why it failed, for people. */
  error?: string | null;
  /** The address the internet sees; absent although `ok`: it could not be learnt. */
  exit_ip?: string | null;
  /**
   * The shortest time, in seconds, after which checks saw the proxy leave by another address without having been asked
   * to; 0: each connection has another one. Absent: no such change was seen.
   */
  exit_lasts_s?: number | null;
  /** Until a connection through the proxy is open. */
  latency_ms?: number | null;
  /** The middle of that city. */
  location?: ExitLocation | null;
  /** Number and name of the network `exit_ip` belongs to: `AS64500 Example Networks`. */
  network?: string | null;
  /** A device would reach the internet through it. */
  ok: boolean;
  /** The system sites see: that of the computer or phone the proxy leaves by, not that of the device. */
  system?: ExitSystem | null;
  /** IANA time zone of `exit_ip`. */
  time_zone?: string | null;
  /** It carries UDP (`socks5` only): QUIC and calls of apps work. Without it their UDP is dropped, never sent around. */
  udp: boolean;
}

/** One proxy of the list. */
export interface ProxyInfo {
  /** It has a rotation link: `proxies.rotate` works. */
  can_rotate: boolean;
  /** Ids of the devices whose configuration names it. */
  devices: string[];
  has_password: boolean;
  host: string;
  id: ProxyId;
  kind: ProxyKind;
  /** The last check of this address; absent: not checked since it was added or changed. */
  last_check?: ProxyCheck | null;
  name?: ProxyName | null;
  port: number;
  /** Why no device can use it, for people: its password was sealed by another user or on another computer. */
  problem?: string | null;
  username?: string | null;
}

/** Kind of upstream proxy. */
export type ProxyKind =
  | "http" | "socks5"
  /** 1.10: TCP only, like `http`; the device's UDP is dropped, never sent around the proxy. */
  | "socks4";

/** Result of `proxies.list`, in the order they were added. */
export interface ProxyList {
  proxies: ProxyInfo[];
}

/** The name of a proxy, for people; two may have the same. */
export type ProxyName = string;

/** Params of `proxies.rotate`. */
export interface RotateProxyParams {
  proxy: ProxyId;
  /** As in `proxies.check`. */
  service?: CheckService | null;
}

/** A link that makes the proxy change its exit address (mobile proxies): called with `GET`, not through the proxy. */
export type RotateUrl = string;

/** A line that gave no new proxy. */
export interface SkippedLine {
  /** From 1. */
  line: number;
  /** The same proxy of the list, its password included, when that is the reason. */
  listed?: ProxyId | null;
  /** For people; never the line itself. */
  reason: string;
}

/** Params of `proxies.update`; what is absent stays. */
export interface UpdateProxyParams {
  /** An empty text takes the name away. */
  name?: string | null;
  proxy: ProxyId;
  /** An empty text takes the link away. */
  rotate_url?: string | null;
  /** Address and user. Without a password in it the stored one stays, as long as host and user name are the same. */
  url?: ProxyUrl | null;
}
