// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The commands behind "Access from other computers" (lea/1 `access.*`, emulator ADR 0031).
import { invoke } from "@tauri-apps/api/core";

/** One address of this computer and the connection it belongs to, as the system calls it ("Ethernet"). */
export interface ComputerAddress {
  address: string;
  connection?: string;
}

export interface NetworkAccess {
  /** Address and port it listens on; absent: off. */
  listening?: string;
  tls: boolean;
  certificate_sha256?: string;
  certificate_file?: string;
  origins: string[];
  hosts: string[];
  /** Where tokens below `manage` may send a screen (emulator ADR 0044); absent: nowhere but to the client itself. */
  stream_hosts?: string[];
  /** Why it does not listen although it was asked to. */
  problem?: string;
  /** Those of its wired and wireless network first, then a VPN's; absent: no network. */
  computer_addresses?: ComputerAddress[];
}

export type Rights = "view" | "control" | "manage";

export interface TokenRequest {
  name: string;
  rights: Rights;
  /** Device ids; absent: every device. */
  devices?: string[];
}

export interface TokenInfo {
  name: string;
  /** Absent: the service does not know the token's level, and it lets nobody in. */
  rights?: Rights;
  devices?: string[];
  created_at_ms: number;
  last_used_at_ms?: number;
  connections: number;
}

export interface AccessList {
  network: NetworkAccess;
  tokens: TokenInfo[];
}

/** Without `listen`: off. */
export interface NetworkChoice {
  listen?: string;
  tls?: boolean;
  origins?: string[];
  hosts?: string[];
  stream_hosts?: string[];
}

export const accessApi = {
  /** Null with a service that cannot switch the network on. */
  list: () => invoke<AccessList | null>("access_list"),
  setNetwork: (choice: NetworkChoice) => invoke<NetworkAccess>("set_network", { choice }),
  /** The only answer with the token. */
  addToken: (request: TokenRequest) => invoke<{ name: string; token: string }>("add_token", { request }),
  removeToken: (name: string) => invoke<void>("remove_token", { name }),
  showCertificate: () => invoke<void>("show_certificate"),
};
