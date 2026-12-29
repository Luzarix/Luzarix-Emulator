// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The address of a proxy as fields of a form and back. No imports but types: `node --test` runs it as it is. */

import type { Proxy, ProxyChange, ProxyKind } from "./proxies-ipc";

export interface ProxyFields {
  kind: ProxyKind;
  host: string;
  port: string;
  user: string;
  /** Empty: the stored one stays. */
  password: string;
  name: string;
  /** Empty: the stored one stays, unless `dropLink`. */
  link: string;
  dropLink: boolean;
}

export function fieldsOf(proxy: Proxy): ProxyFields {
  return {
    kind: proxy.kind, host: proxy.host, port: String(proxy.port), user: proxy.username ?? "", password: "", name: proxy.name ?? "", link: "", dropLink: false,
  };
}

/** `kind://[user[:password]@]host:port`; user and password are written so that any character can be in them. */
export function urlOf({ kind, host, port, user, password }: Pick<ProxyFields, "kind" | "host" | "port" | "user" | "password">): string {
  const secret = password ? `:${encodeURIComponent(password)}` : "";
  const who = user.trim() ? `${encodeURIComponent(user.trim())}${secret}@` : "";
  return `${kind}://${who}${host.trim()}:${port.trim()}`;
}

/** What keeps the fields from being saved, or `null`. */
export function problemOf(fields: ProxyFields): string | null {
  if (!/^[^\s:/@]+$/.test(fields.host.trim())) return "The host is a name or an IPv4 address, without the port";
  const port = Number(fields.port.trim());
  if (!/^\d{1,5}$/.test(fields.port.trim()) || port < 1 || port > 65535) return "The port is a number from 1 to 65535";
  if (fields.password && !fields.user.trim()) return "A password needs a user name";
  if (fields.link.trim() && !isLink(fields.link)) return "The rotation link begins with http:// or https://";
  return null;
}

export const isLink = (text: string) => /^https?:\/\/\S+$/i.test(text.trim());

/** Only what differs from the stored proxy; `null` when nothing does. */
export function changeOf(proxy: Proxy, fields: ProxyFields): ProxyChange | null {
  const change: ProxyChange = { proxy: proxy.id };
  const stored = fieldsOf(proxy);
  const moved = (["kind", "host", "port", "user"] as const).some((key) => fields[key].trim() !== stored[key]);
  if (moved || fields.password) change.url = urlOf(fields);
  if (fields.name.trim() !== stored.name) change.name = fields.name.trim();
  if (fields.link.trim()) change.rotate_url = fields.link.trim();
  else if (fields.dropLink) change.rotate_url = "";
  return Object.keys(change).length > 1 ? change : null;
}

/** Another host or user name: the service does not use the stored password there. */
export function losesPassword(proxy: Proxy, fields: ProxyFields): boolean {
  const moved = fields.host.trim().toLowerCase() !== proxy.host || fields.user.trim() !== (proxy.username ?? "");
  return proxy.has_password && !fields.password && moved;
}
