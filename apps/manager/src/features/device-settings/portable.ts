// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** A configuration as a file to keep or share: without what belongs to one device or person.
 *  No imports but types: `node --test` runs it as it is. */

import type { Config } from "./draft";

const textOf = (config: Config) => JSON.stringify(config, null, 2);

export interface Portable {
  text: string;
  /** What was left out, in words for the user. */
  omitted: string[];
}

/** The proxy's address without `user:password@`: up to the last `@`, as a password may hold any character. */
export function proxyWithoutUser(url: string): string {
  return url.replace(/^([a-z][a-z0-9+.-]*:\/\/)?.*@/is, "$1");
}

export function portable(config: Config): Portable {
  const omitted: string[] = [];
  if (typeof config.network !== "object" || config.network === null) return { text: `${textOf(config)}\n`, omitted };
  const network = { ...config.network } as Config;
  if (typeof network.proxy === "string" && proxyWithoutUser(network.proxy) !== network.proxy) {
    network.proxy = proxyWithoutUser(network.proxy);
    omitted.push("the proxy's user and password");
  }
  if (network.proxy_id !== undefined) {
    delete network.proxy_id;
    omitted.push("the proxy, which is in the list of this computer");
  }
  if (network.number !== undefined) {
    delete network.number;
    omitted.push("the SIM's phone number");
  }
  return { text: `${textOf({ ...config, network })}\n`, omitted };
}

/** A file name the system accepts, from the device's name. */
export function fileName(device: string): string {
  const safe = device.replace(/[<>:"/\\|?*]/g, "_").trim();
  return `${safe || "device"}.luz.json`;
}
