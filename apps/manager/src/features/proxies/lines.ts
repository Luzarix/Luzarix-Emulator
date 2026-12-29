// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Lines of proxies as people paste them, and what became of each. The service reads them, not the manager.
 *  No imports but types: `node --test` runs it as it is. */

import type { ImportedProxies, Proxy, ProxyKind } from "./proxies-ipc";

/** The lines that name a proxy, by number from 1: neither empty nor a remark (`#`). */
export function proxyLines(text: string): { line: number; text: string }[] {
  return text
    .split("\n")
    .map((line, index) => ({ line: index + 1, text: line.trim() }))
    .filter(({ text }) => text !== "" && !text.startsWith("#"));
}

/** Some line does not say what kind it is. */
export function needsKind(text: string): boolean {
  return proxyLines(text).some((line) => !line.text.includes("://"));
}

/** `host:port:user:password`, although the password may have an `@` in it. */
const ADDRESS_FIRST = /^[^:@]*\.[^:@]*:\d{1,5}:[^:]*:/;

/** The proxy of one line as the URL that a check takes, or `null` when it names none. The forms are those the service
 *  reads (`proxies.import`); what else is wrong with one, its answer says. */
export function urlOfLine(line: string, kind: ProxyKind): string | null {
  const [, scheme, whole = ""] = /^(?:([a-z0-9]+):\/\/)?(.*)$/i.exec(line.trim()) ?? [];
  const text = scheme ? whole.replace(/\/$/, "") : whole;
  const at = text.lastIndexOf("@");
  const named = at < 0 || (!scheme && ADDRESS_FIRST.test(text));
  const [host, port, user, password] = named ? split(text, 4) : [...split(text.slice(at + 1), 2), ...split(text.slice(0, at), 2).map(scheme ? decoded : String)];
  // Three parts are none of the forms.
  if (!/^[\w.-]+$/.test(host) || !/^\d{1,5}$/.test(port ?? "") || (named && user !== undefined && password === undefined)) return null;
  const secret = password === undefined ? "" : `:${encodeURIComponent(password)}`;
  return `${(scheme ?? kind).toLowerCase()}://${user ? `${encodeURIComponent(user)}${secret}@` : ""}${host}:${port}`;
}

/** The parts between colons, at most so many: the last one has the rest. */
function split(text: string, most: number): string[] {
  const parts = text.split(":");
  return [...parts.slice(0, most - 1), ...(parts.length < most ? [] : [parts.slice(most - 1).join(":")])];
}

/** In a URL user and password may be percent-encoded. */
function decoded(text: string): string {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

export type Outcome =
  | { line: number; result: "added"; proxy: Proxy }
  /** The list had it already. */
  | { line: number; result: "listed"; reason: string; id: string }
  | { line: number; result: "refused"; reason: string };

/** What became of each line, the refused ones first. The added ones come in the order of their lines. */
export function outcomes(text: string, { added, skipped }: ImportedProxies): Outcome[] {
  const left = new Set(skipped.map((item) => item.line));
  const taken = proxyLines(text).filter(({ line }) => !left.has(line));
  const all: Outcome[] = [
    ...skipped.map((item): Outcome => {
      const { line, reason } = item;
      return item.listed ? { line, reason, result: "listed", id: item.listed } : { line, reason, result: "refused" };
    }),
    ...added.map((proxy, index): Outcome => ({ line: taken[index]?.line ?? index + 1, result: "added", proxy })),
  ];
  const rank = { refused: 0, listed: 1, added: 2 };
  return all.sort((a, b) => rank[a.result] - rank[b.result] || a.line - b.line);
}

/** The text with the refused lines alone, to be corrected. */
export function refusedLines(text: string, { skipped }: ImportedProxies): string {
  const refused = new Set(skipped.filter((item) => !item.listed).map((item) => item.line));
  return proxyLines(text)
    .filter(({ line }) => refused.has(line))
    .map((line) => line.text)
    .join("\n");
}

const count = (number: number, one: string, many: string) => `${number} ${number === 1 ? one : many}`;

/** One line about the whole. */
export function importedText({ added, skipped }: ImportedProxies): string {
  const listed = skipped.filter((item) => item.listed).length;
  const refused = skipped.length - listed;
  const parts = [
    added.length > 0 || listed === 0 ? `${count(added.length, "proxy", "proxies")} added` : null,
    listed > 0 && `${listed} in the list already`,
    refused > 0 && `${count(refused, "line", "lines")} not understood`,
  ];
  return parts.filter(Boolean).join(", ");
}
