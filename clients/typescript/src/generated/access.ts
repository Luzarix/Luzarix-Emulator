// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

/** Result of `access.list`. */
export interface AccessList {
  network: NetworkAccess;
  /** By name. */
  tokens: TokenInfo[];
}

/** One address of this computer. */
export interface ComputerAddress {
  address: string;
  /** The connection it belongs to, as the system calls it (`Ethernet`). */
  connection?: string | null;
}

/** No members: the result of methods that only report success. */
export type Empty = Record<string, never>;

/** Whether and how the service listens on the network. */
export interface NetworkAccess {
  /** With the service's own certificate: its file (PEM), for clients that trust exactly this one. */
  certificate_file?: string | null;
  /** With `tls`: the SHA-256 of the certificate (DER) in hex, which a client compares. */
  certificate_sha256?: string | null;
  /**
   * This computer's addresses, for choosing where to listen: those of its wired and wireless network first, then those
   * of a VPN or a virtual switch. Absent without a network.
   */
  computer_addresses?: ComputerAddress[];
  /** Names of this computer clients may use besides its addresses. */
  hosts: string[];
  /** Address and port it listens on; absent: the network is off. */
  listening?: string | null;
  /** Web pages that may connect (`https://panel.example`). */
  origins: string[];
  /** Why it does not listen although it was asked to, for people. */
  problem?: string | null;
  /** Where tokens below `manage` may send a screen, besides the client's own address. */
  stream_hosts?: string[];
  /** Whether clients connect with TLS (`wss://`), always so beyond this computer. */
  tls: boolean;
}

/** Params of `access.set_network`: the member `network` of `settings.json` as a whole; what is left out is not set. */
export interface NetworkChoice {
  /** A certificate chain of your own (PEM file); together with `key`. Without it the service makes one. */
  certificate?: string | null;
  /** Names of this computer clients may use besides its addresses. */
  hosts?: string[];
  key?: string | null;
  /** IP address and port to listen on, for example `192.168.1.20:7440`; absent or `null`: the network is off. */
  listen?: string | null;
  /** Web pages that may connect (`https://panel.example`). */
  origins?: string[];
  /**
   * Host names or addresses `stream.start` may send a screen to for tokens below `manage`, besides the client's own
   * address (`media.example`, `192.0.2.40`; without a port).
   */
  stream_hosts?: string[];
  /** `true`: TLS on this computer's own address too. Every other address always has it, `false` there is an error. */
  tls?: boolean | null;
}

/** What the clients with a token may do; each level contains the one before it (ADR 0044). */
export type Rights =
  /** See the devices, their states and events, the screen as a stream, statistics. */
  | "view"
  /** And work in them: input, clipboard, position, network conditions, start and stop. */
  | "control"
  /** And everything else a client over the network may do: create, change, clone, delete, images, layers, downloads. */
  | "manage";

/** Result of `access.add`. The token is shown here and never again: the service keeps its SHA-256 only. */
export interface TokenAdded {
  created_at_ms: number;
  devices?: string[] | null;
  name: TokenName;
  rights: Rights;
  /** `luz_` and 256 random bits in hex. Whoever has it can do what its level allows. */
  token: string;
}

/** One token, without the token. */
export interface TokenInfo {
  /** Clients signed in with it now. */
  connections: number;
  created_at_ms: number;
  /** Ids of the devices it is for; absent: every device. A deleted device stays in the list. */
  devices?: string[] | null;
  /** When a client last signed in with it; absent: never. */
  last_used_at_ms?: number | null;
  name: TokenName;
  /** Absent: what is kept of the token is nothing this service knows, and nobody gets in with it. */
  rights?: Rights | null;
}

/** Name of a token: which program or computer it was made for. */
export type TokenName = string;

/** Params of `access.add`. What a token may do is fixed for its life. */
export interface TokenRequest {
  /**
   * Ids of the devices it is for: no other device exists for its clients. With `view` and `control` only. Absent: every
   * device, also those made later.
   */
  devices?: string[] | null;
  name: TokenName;
  /** Absent: `manage`. */
  rights?: Rights | null;
}

/** Params of the methods that name a token. */
export interface TokenTarget {
  name: TokenName;
}
