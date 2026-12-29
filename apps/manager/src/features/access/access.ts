// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// What the access section decides without the window: the choice it sends and the words it shows.
import type { ComputerAddress, NetworkAccess, NetworkChoice, Rights, TokenInfo, TokenRequest } from "./access-ipc";

export const PORT = 7440;

export type Reach = "computer" | "network";

export const TOKEN_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

/** One web page or host per line; empty lines and a trailing slash are dropped (browsers name an origin without it). */
export function parseLines(text: string): string[] {
  const lines = text.split("\n").map((line) => line.trim().replace(/\/+$/, "")).filter(Boolean);
  return [...new Set(lines)];
}

/** The levels of a token (emulator ADR 0044), the one chosen first at the top. Each has all of the ones below `View`. */
export const LEVELS: { value: Rights; label: string; text: string }[] = [
  { value: "control", label: "Control", text: "See the devices, work in them, start and stop them." },
  { value: "view", label: "View", text: "Only see and hear the devices: their screens, passwords typed on them too, and their sound." },
  { value: "manage", label: "Manage", text: "Everything over the network: also create, change and delete devices, images and layers." },
];

/** `devices` are ids; none chosen, or `manage`: every device, so none is named. */
export function tokenRequest(name: string, rights: Rights, devices: readonly string[]): TokenRequest {
  return rights === "manage" || devices.length === 0 ? { name, rights } : { name, rights, devices: [...devices] };
}

/** What a token allows, as the list shows it. `names`: the devices there are, by id. */
export function rightsLine(token: TokenInfo, names: ReadonlyMap<string, string>): string {
  const level = LEVELS.find((item) => item.value === token.rights);
  if (!level) return "Lets nobody in: made by a newer version";
  if (!token.devices) return `${level.label} · every device`;
  const known = token.devices.flatMap((id) => names.get(id) ?? []);
  const gone = token.devices.length - known.length;
  if (gone > 0) known.push(gone === 1 ? "a deleted device" : `${gone} deleted devices`);
  return `${level.label} · only ${known.join(", ")}`;
}

/** The computer's address that is chosen first: where it listens now, else the first of the service's list. */
export function addressOf(network: NetworkAccess): string | undefined {
  const own = network.computer_addresses ?? [];
  return (own.find(({ address }) => network.listening?.startsWith(`${address}:`)) ?? own[0])?.address;
}

export const addressLine = ({ address, connection }: ComputerAddress) => (connection ? `${address} · ${connection}` : address);

/** The whole `network` member: names of the computer that were set elsewhere are sent again. `own`: the computer's address in the network. */
export function choiceFor(reach: Reach, own: string | undefined, network: NetworkAccess, origins: string, streamHosts: string): NetworkChoice | null {
  const address = reach === "computer" ? "127.0.0.1" : own;
  if (!address) return null;
  const host = address.includes(":") ? `[${address}]` : address;
  const choice = { listen: `${host}:${PORT}`, tls: true, origins: parseLines(origins), hosts: network.hosts };
  const hosts = parseLines(streamHosts);
  return hosts.length ? { ...choice, stream_hosts: hosts } : choice;
}

/** Whether the service is set to listen: it listens, or says why it cannot. */
export function isOn(network: NetworkAccess): boolean {
  return network.listening !== undefined || network.problem !== undefined;
}

export function reachOf(network: NetworkAccess): Reach {
  return network.listening?.startsWith("127.") || network.listening?.startsWith("[::1]") ? "computer" : "network";
}

export const connected = (tokens: TokenInfo[]) => tokens.reduce((sum, token) => sum + token.connections, 0);

export function tokenUse(token: TokenInfo, now: number): string {
  if (token.connections > 0) return token.connections === 1 ? "Connected now" : `Connected now (${token.connections})`;
  if (token.last_used_at_ms === undefined) return "Never used";
  const minutes = Math.floor(Math.max(0, now - token.last_used_at_ms) / 60_000);
  if (minutes < 1) return "Used just now";
  if (minutes < 60) return `Used ${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `Used ${hours} h ago`;
  return `Used on ${new Date(token.last_used_at_ms).toLocaleDateString("en-US", { dateStyle: "medium" })}`;
}
