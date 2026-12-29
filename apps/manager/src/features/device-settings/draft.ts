// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The draft of a device's configuration (`luz-config`): the form and the text are the same document.
 *  A member left out stays out: nothing writes a default. No imports: `node --test` runs it as it is. */

export type Config = { [member: string]: unknown };

export interface TextError {
  message: string;
  /** 1-based line of the text, when known. */
  line: number | null;
}

export interface Draft {
  /** The last configuration that was a JSON object. */
  config: Config;
  text: string;
  /** Set while the text is not a JSON object: the form waits for it. */
  error: TextError | null;
}

export function isObject(value: unknown): value is Config {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function textOf(config: Config): string {
  return JSON.stringify(config, null, 2);
}

export function openDraft(config: Config): Draft {
  return { config, text: textOf(config), error: null };
}

/** The member at a dotted path; `undefined` when it is left out. */
export function member(config: Config, path: string): unknown {
  return path.split(".").reduce<unknown>((value, key) => (isObject(value) ? value[key] : undefined), config);
}

/** A copy with the member set, or left out when `value` is `undefined`; a group it empties goes too. */
export function withMember(config: Config, path: string, value: unknown): Config {
  const [key, ...rest] = path.split(".") as [string, ...string[]];
  const out: Config = { ...config };
  let next = value;
  if (rest.length > 0) {
    const group = isObject(config[key]) ? (config[key] as Config) : {};
    const changed = withMember(group, rest.join("."), value);
    next = Object.keys(changed).length === 0 ? undefined : changed;
  }
  if (next === undefined) delete out[key];
  else out[key] = next;
  return out;
}

/** The lowest `1.<minor>` that knows the members used (`docs/config.md`, "Versioning"). */
function requiredMinor(config: Config): number {
  const latest = [config.root, config.apps, config.recovery, config.time_zone, member(config, "network.proxy_id")];
  if (latest.some((value) => value !== undefined)) return 4;
  if (member(config, "gpu.mode") !== undefined) return 3;
  if (config.layers !== undefined) return 2;
  const added = [config.network, config.wallpaper, member(config, "display.keep_on")];
  return added.some((value) => value !== undefined) ? 1 : 0;
}

/** The format version is raised when the form used a newer member; never lowered. */
export function withVersion(config: Config): Config {
  const match = /^1\.(\d+)$/.exec(String(config.luz_config));
  const needed = requiredMinor(config);
  return match && Number(match[1]) < needed ? { ...config, luz_config: `1.${needed}` } : config;
}

/** Root is on unless switched off: `root: true` is never written. */
export function withRoot(config: Config, on: boolean): Config {
  return withMember(config, "root", on ? undefined : false);
}

/** The optional apps of the device (ADR 0051); none: the member is left out. */
export function withApp(config: Config, name: string, on: boolean): Config {
  const others = (Array.isArray(config.apps) ? config.apps : []).filter((app) => app !== name);
  const apps = on ? [...others, name] : others;
  return withMember(config, "apps", apps.length > 0 ? apps : undefined);
}

/** A change made in the form: the text follows. */
export function changeForm(draft: Draft, change: (config: Config) => Config): Draft {
  if (draft.error) return draft;
  return openDraft(withVersion(change(draft.config)));
}

export function lineAt(text: string, position: number): number {
  return text.slice(0, position).split("\n").length;
}

function parseError(text: string, cause: unknown): TextError {
  const full = cause instanceof Error ? cause.message : String(cause);
  const line = /line (\d+)/.exec(full);
  const position = /position (\d+)/.exec(full);
  // The line is said in front of the message, so the engine's own place at its end is left out.
  const message = full.replace(/ (in JSON )?at position \d+( \(line \d+ column \d+\))?$/, "");
  if (line) return { message, line: Number(line[1]) };
  return { message, line: position ? lineAt(text, Number(position[1])) : null };
}

/** A change made in the text: the form follows once it is a JSON object again. */
export function changeText(draft: Draft, text: string): Draft {
  try {
    const parsed: unknown = JSON.parse(text);
    if (!isObject(parsed)) return { config: draft.config, text, error: { message: "A configuration is a JSON object: { … }", line: 1 } };
    return { config: parsed, text, error: null };
  } catch (cause) {
    return { config: draft.config, text, error: parseError(text, cause) };
  }
}

/** Key order and spacing do not make a change. */
function canonical(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (!isObject(value)) return JSON.stringify(value) ?? "null";
  const keys = Object.keys(value).sort();
  return `{${keys.map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
}

export function isChanged(draft: Draft, saved: Config): boolean {
  return draft.error !== null || canonical(draft.config) !== canonical(saved);
}

/** A switch of `recovery` (ADR 0046): only the choice against its default is written. */
export function withRecovery(config: Config, member: "after_failure" | "when_frozen", on: boolean): Config {
  const standard = member === "after_failure";
  return withMember(config, `recovery.${member}`, on === standard ? undefined : on);
}

export type NetworkMode = "wifi" | "mobile" | "none";

/** Another kind of network: the proxy stays where it can be used; `undefined` leaves the member out. */
export function withNetworkMode(config: Config, mode: NetworkMode | undefined, country: string): Config {
  if (mode === undefined) return withMember(config, "network", undefined);
  const current = isObject(config.network) ? config.network : {};
  if (current.mode === mode) return config;
  const network: Config = { mode };
  if (mode === "mobile") network.country = country;
  if (mode !== "none") for (const key of ["proxy", "proxy_id"]) if (current[key] !== undefined) network[key] = current[key];
  return { ...config, network };
}

/** Another country has other operators: the named one goes. */
export function withCountry(config: Config, country: string): Config {
  return withMember(withMember(config, "network.country", country), "network.operator", undefined);
}

/** One of the two members, never both; without a network member it means Wi-Fi with that proxy. */
function withUpstream(config: Config, key: "proxy" | "proxy_id", value: string | undefined): Config {
  const network: Config = isObject(config.network) ? { ...config.network } : { mode: "wifi" };
  delete network.proxy;
  delete network.proxy_id;
  if (value) return { ...config, network: { ...network, [key]: value } };
  // Plain Wi-Fi is the default: removing the proxy leaves nothing to write.
  return network.mode === "wifi" && Object.keys(network).length === 1 ? withMember(config, "network", undefined) : { ...config, network };
}

/** An address in the configuration itself; empty: a direct connection. */
export const withProxy = (config: Config, proxy: string) => withUpstream(config, "proxy", proxy.trim() || undefined);

/** A proxy of the service's list (ADR 0049); `undefined`: a direct connection. */
export const withProxyId = (config: Config, id: string | undefined) => withUpstream(config, "proxy_id", id);

/** Whether the proxy alone differs: that can be saved while the device runs. */
export function onlyProxyChanged(draft: Draft, saved: Config): boolean {
  if (!isChanged(draft, saved) || draft.error) return false;
  // The version is raised with the first proxy of the list.
  const rest = (config: Config) => canonical({ ...withProxy(config, ""), luz_config: "" });
  return rest(draft.config) === rest(saved);
}
