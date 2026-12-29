// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The entry for web pages (`@luzarix/emulator/browser`): the same typed client over the network, no Node modules.

import { connectBrowserSocket, type BrowserSocketOptions } from "./network/browser-socket.js";
import { ApiClient, type SessionOptions } from "./session.js";

export type NetworkOptions = SessionOptions & BrowserSocketOptions;

export class Client extends ApiClient {
  /**
   * Connects to a service on the network (`docs/api.md`, "Network access"). The page's origin must be among the
   * allowed web pages, and the browser must trust the certificate: it offers no way to pin one.
   */
  static async connectNetwork(options: NetworkOptions): Promise<Client> {
    return Client.open(await connectBrowserSocket(options), options);
  }
}

export type { SessionOptions };
export {
  CALL_TIMEOUT_MS,
  type AnyEventListener,
  type CallArgs,
  type CallOptions,
  type EventListener,
} from "./connection.js";
export type { PullOptions } from "./downloads.js";
export { ApiError, type ApiErrorKind } from "./errors.js";
export * from "./generated/index.js";
export { MESSAGE_LIMIT, type Transport } from "./link.js";
