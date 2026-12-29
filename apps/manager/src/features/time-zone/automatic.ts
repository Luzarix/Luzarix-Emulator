// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Which time zone a device gets when none is chosen (ADR 0053), and how that is said. No imports but types and the
 *  words beside it: `node --test` runs it as it is. */

import type { Proxy, ProxyCheck } from "../proxies/proxies-ipc";
import { offsetOf, zoneName } from "./zones.ts";

/** What the device goes online through, as far as it decides the time zone. */
export type Through =
  | { by: "mobile"; country: string }
  /** `check`: the last one of a proxy of the list; `checking`: another one is on its way. */
  | { by: "proxy"; check: ProxyCheck | undefined; checking?: boolean }
  /** A proxy that stands in the configuration itself: nobody checks it. */
  | { by: "own proxy" }
  /** As this computer, or not at all. */
  | { by: "computer" };

/** The network of a configuration, as it is written there or chosen for a new device. */
interface NetworkMember {
  mode?: unknown;
  country?: unknown;
  proxy?: unknown;
  proxy_id?: unknown;
}

/** `find`: the proxies of the list; `checking`: those a check goes on for. */
export function throughOf(network: NetworkMember | undefined, find: (id: string) => Pick<Proxy, "last_check"> | undefined, checking: ReadonlySet<string>): Through {
  if (network?.mode === "mobile") return { by: "mobile", country: String(network.country ?? "") };
  if (!network || network.mode === "none") return { by: "computer" };
  if (network.proxy) return { by: "own proxy" };
  if (!network.proxy_id) return { by: "computer" };
  const id = String(network.proxy_id);
  return { by: "proxy", check: find(id)?.last_check, checking: checking.has(id) };
}

const KEEPS = "Android keeps the one it has, GMT at first";

/** What the device will have, in one line. */
export function automaticLine(through: Through, computer: string): string {
  switch (through.by) {
    // Named, not only "as this computer": behind a VPN in another country the two do not match, and that has to show.
    case "computer":
      return `${zoneName(computer)}, as this computer`;
    case "mobile":
      return `Told by the mobile network${through.country ? ` (${through.country})` : ""}`;
    case "own proxy":
      return `Not known for a proxy outside the list: ${KEEPS}`;
    case "proxy": {
      const { check, checking } = through;
      if (checking) return "That of the proxy, which is being checked";
      if (check?.ok) return check.time_zone ? `${zoneName(check.time_zone)}, after the proxy` : `Not known, the check could not learn it: ${KEEPS}`;
      return `Not known, check the proxy first: until then ${KEEPS}`;
    }
  }
}

/** What a chosen one means; `warn`: the proxy comes out where it is another time, and apps can see both. */
export function chosenLine(zone: string, through: Through, now: Date): { line: string; warn: boolean } {
  const here = offsetOf(zone, now);
  if (!here) return { line: "No time zone has this name", warn: true };
  const exit = through.by === "proxy" && through.check?.ok ? through.check.time_zone : undefined;
  if (exit && offsetOf(exit, now) !== here) return { line: `${here}, but the proxy is in ${zoneName(exit)}: apps can see both`, warn: true };
  return { line: `${here}, whatever the device connects through`, warn: false };
}
