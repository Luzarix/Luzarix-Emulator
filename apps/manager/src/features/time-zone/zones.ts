// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The time zones there are, as the web view knows them (IANA). No imports: `node --test` runs it as it is. */

export interface Zone {
  /** What a configuration names. */
  id: string;
  /** What it is called today. */
  name: string;
  /** `UTC+02:00`, daylight saving included. */
  offset: string;
  country?: string;
  /** What the search looks through, in lower case. */
  text: string;
}

/** The web view gives the names from before; the service and Android know both, older ones only these. */
const TODAY: Record<string, string> = {
  "Africa/Asmera": "Africa/Asmara",
  "America/Buenos_Aires": "America/Argentina/Buenos_Aires",
  "America/Godthab": "America/Nuuk",
  "America/Indianapolis": "America/Indiana/Indianapolis",
  "America/Louisville": "America/Kentucky/Louisville",
  "Asia/Calcutta": "Asia/Kolkata",
  "Asia/Katmandu": "Asia/Kathmandu",
  "Asia/Rangoon": "Asia/Yangon",
  "Asia/Saigon": "Asia/Ho_Chi_Minh",
  "Atlantic/Faeroe": "Atlantic/Faroe",
  "Europe/Kiev": "Europe/Kyiv",
  "Pacific/Enderbury": "Pacific/Kanton",
  "Pacific/Ponape": "Pacific/Pohnpei",
  "Pacific/Truk": "Pacific/Chuuk",
};

/** For people: `Europe/Kyiv`, `America/New York`. */
export const zoneName = (id: string) => (TODAY[id] ?? id).replaceAll("_", " ");

/** `UTC+02:00`; empty for a name nobody knows. */
export function offsetOf(id: string, at: Date): string {
  try {
    const parts = new Intl.DateTimeFormat("en", { timeZone: id, timeZoneName: "longOffset" }).formatToParts(at);
    return (parts.find((part) => part.type === "timeZoneName")?.value ?? "").replace("GMT", "UTC").replace("+00:00", "");
  } catch {
    return "";
  }
}

/** The time zone of this computer, which its devices have when they go online as it does. */
export const zoneOfComputer = (): string => new Intl.DateTimeFormat("en").resolvedOptions().timeZone;

function zonesOf(region: string): readonly string[] {
  const locale = new Intl.Locale(`und-${region}`) as Intl.Locale & { getTimeZones?: () => string[]; timeZones?: string[] };
  // A region that is no more (`SU`) becomes the one that follows it: that one is asked for by itself.
  if (locale.region !== region) return [];
  return locale.getTimeZones?.() ?? locale.timeZones ?? [];
}

/** Makes the list in small steps, each of which takes well under a millisecond; the list is what it returns. */
export function* steps(at: Date): Generator<void, Zone[]> {
  const regions = new Intl.DisplayNames("en", { type: "region", fallback: "none" });
  const countries = new Map<string, string>();
  for (let code = 0; code < 26 * 26; code++) {
    const region = String.fromCharCode(65 + Math.floor(code / 26), 65 + (code % 26));
    const name = regions.of(region);
    if (!name) continue;
    for (const id of zonesOf(region)) if (!countries.has(id)) countries.set(id, name);
    yield;
  }
  const zones: Zone[] = [];
  for (const id of Intl.supportedValuesOf("timeZone")) {
    const [name, offset, country] = [zoneName(id), offsetOf(id, at), countries.get(id)];
    zones.push({ id, name, offset, country, text: `${name} ${id} ${country ?? ""} ${offset} ${shortOffset(offset)}`.toLowerCase() });
    yield;
  }
  return zones.sort((a, b) => a.name.localeCompare(b.name, "en"));
}

/** `UTC+02:00` as people type it: `UTC+2`, `GMT+2`. */
function shortOffset(offset: string): string {
  const short = offset.replace(/([+-])0?(\d+):00/, "$1$2").replace(/([+-])0(\d:)/, "$1$2");
  return `${short} ${short.replace("UTC", "GMT")}`;
}
