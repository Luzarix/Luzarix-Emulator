// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Which service tells the exit address in a check: chosen once, kept by the Manager, used by every check it starts. No
 *  imports: `node --test` runs it as it is. */

/** Services that answer with the caller's address as plain text. */
export const CHECK_SERVICES: readonly { name: string; url: string }[] = [
  { name: "ipify.org", url: "https://api.ipify.org/" },
  { name: "Amazon AWS", url: "https://checkip.amazonaws.com/" },
  { name: "icanhazip.com", url: "https://icanhazip.com/" },
  { name: "ifconfig.me", url: "https://ifconfig.me/ip" },
  { name: "ipinfo.io", url: "https://ipinfo.io/ip" },
];

/** No choice: Luzarix takes one that answers. */
export const AUTOMATIC = "";

const KEY = "lx.proxy-check-service";

/** The address of a service written by hand, or `null` when it is none: `https://` only, the host with a dot in it. */
export function serviceUrl(text: string): string | null {
  const written = text.trim();
  if (!written || /\s/.test(written)) return null;
  try {
    const url = new URL(written.includes("://") ? written : `https://${written}`);
    return url.protocol === "https:" && url.hostname.includes(".") && !url.username ? url.href : null;
  } catch {
    return null;
  }
}

const known = (service: string) => CHECK_SERVICES.find(({ url }) => url === service);

/** Neither chosen by itself nor one of the known ones. */
export const isOwnService = (service: string) => service !== AUTOMATIC && !known(service);

/** What it is called; one of the person's own by its address. */
export function serviceName(service: string): string {
  if (service === AUTOMATIC) return "Automatic";
  return known(service)?.name ?? service.replace(/^https:\/\/|\/$/g, "");
}

/** The one chosen last time. */
export function keptService(storage: Pick<Storage, "getItem">): string {
  try {
    return serviceUrl(storage.getItem(KEY) ?? "") ?? AUTOMATIC;
  } catch {
    return AUTOMATIC;
  }
}

/** Without storage the choice lasts until the window closes. */
export function keepService(storage: Pick<Storage, "setItem">, service: string): void {
  try {
    storage.setItem(KEY, service);
  } catch {
    return;
  }
}
