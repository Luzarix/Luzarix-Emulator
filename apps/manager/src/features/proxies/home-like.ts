// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Whether a proxy looks like the home connection of an Android device, by its last check. Whose network its address is
 *  in, a home provider's or a data centre's, is not judged: the check only names it. What the check did
 *  not find out is not told. No imports but types: `node --test` runs it as it is. */

import type { ExitSystem, ProxyCheck } from "./proxies-ipc";

export const SYSTEMS: Record<ExitSystem, string> = { linux: "Linux or Android", windows: "Windows", apple: "macOS or iOS" };

/** What tells a connection from that of an Android device at home. */
export type Telltale = "system" | "udp" | "moves";

/** An address that lasted longer is taken for one of a home: those get another one after a day or a restart. */
const LASTING_S = 6 * 3600;

/** The proxy was seen to change its exit address by itself. */
export const movesByItself = (check: ProxyCheck) => check.exit_lasts_s !== undefined && check.exit_lasts_s < LASTING_S;

export function telltales(check: ProxyCheck): Telltale[] {
  if (!check.ok) return [];
  const found: Telltale[] = [];
  if (check.system && check.system !== "linux") found.push("system");
  if (!check.udp) found.push("udp");
  if (movesByItself(check)) found.push("moves");
  return found;
}

/** It works, what opens its connections is known, and nothing speaks against it. */
export function isHomeLike(check: ProxyCheck | undefined): boolean {
  return check?.ok === true && check.system === "linux" && telltales(check).length === 0;
}

export const HOME_LIKE = "Like a home connection of an Android device: it leaves by Linux or Android, carries UDP and keeps its address.";

/** Under the facts of a check, one of which is its network. */
export const homeLikeLine = (check: ProxyCheck) => `${HOME_LIKE} Whose network it is, ${check.network ? "the line above tells" : "the check could not learn"}.`;

/** `10 min`, `2 h`: how long an exit address lasted at least once. */
function lasted(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60));
  return minutes < 60 ? `${minutes} min` : `${Math.round(minutes / 60)} h`;
}

/** What speaks against it, in a word or two each. */
export function shortReasons(check: ProxyCheck): string[] {
  const words: Record<Telltale, string> = { system: check.system ? SYSTEMS[check.system] : "", udp: "no UDP", moves: "changes address" };
  return telltales(check).map((telltale) => words[telltale]);
}

/** What speaks against it, and what that means. */
export function longReasons(check: ProxyCheck): string[] {
  const often = check.exit_lasts_s ? `Its exit address changes by itself, seen after ${lasted(check.exit_lasts_s)}.` : "Every connection leaves by another address.";
  const words: Record<Telltale, string> = {
    system: `It leaves by ${check.system ? SYSTEMS[check.system] : ""}: an app that looks closely can see that this is no Android device.`,
    udp: "It carries no UDP: calls in apps may not work, and that is rare at home.",
    moves: `${often} For accounts, take a proxy whose address stays (“sticky” or “static”).`,
  };
  return telltales(check).map((telltale) => words[telltale]);
}
