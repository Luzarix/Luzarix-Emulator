// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The client of Node: connects to the user's `luzd` (starting it when it does not run), or to one over the network.

import { defaultEndpoint } from "./endpoint.js";
import { ApiError } from "./errors.js";
import { connectWs } from "./network/node.js";
import type { NodeCertificate } from "./network/certificate.js";
import { ApiClient, type SessionOptions } from "./session.js";
import { startService } from "./service.js";
import { connectLocal } from "./transport.js";

export type { SessionOptions };

const CONNECT_TIMEOUT_MS = 2_000;
const START_WAIT_MS = 10_000;

export interface ConnectOptions extends SessionOptions {
  /** Another service than the user's own. */
  endpoint?: string;
  /** The program to start; else `LUZD_EXE`, else `luzd` on the `PATH`. */
  luzd?: string;
  /** Whether to start the service when nothing answers (default: yes). */
  start?: boolean;
  /** How long to wait for the endpoint before starting the service. */
  connectTimeoutMs?: number;
}

export interface NetworkOptions extends SessionOptions {
  /** `192.168.1.20:7440` (TLS), or `wss://…`; `ws://…` for this computer only. */
  address: string;
  /** A token of `luzctl access add` or of the Manager. */
  token: string;
  /** Which certificate to trust; without it the usual authorities. */
  certificate?: NodeCertificate;
  /** How long the connection may take (default 10 s). */
  connectTimeoutMs?: number;
}

export class Client extends ApiClient {
  static async connect(options: ConnectOptions): Promise<Client> {
    const endpoint = options.endpoint ?? await defaultEndpoint();
    let transport = await connectLocal(endpoint, options.connectTimeoutMs ?? CONNECT_TIMEOUT_MS);
    if (!transport && (options.start ?? true)) {
      await startService(options.luzd);
      transport = await connectLocal(endpoint, START_WAIT_MS);
    }
    if (!transport) throw new ApiError("transport", `the emulator service does not answer at ${endpoint}`);
    return Client.open(transport, options);
  }

  /** The same client for a service on the network (`docs/api.md`, "Network access"). Starts nothing. */
  static async connectNetwork(options: NetworkOptions): Promise<Client> {
    return Client.open(await connectWs(options), options);
  }
}
