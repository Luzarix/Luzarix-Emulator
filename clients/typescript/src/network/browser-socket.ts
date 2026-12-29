// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The network transport of a browser: its own `WebSocket`, the token as a subprotocol. No Node modules.

import { ApiError } from "../errors.js";
import { MESSAGE_LIMIT, type Transport } from "../link.js";
import { checkToken, closeError, parseAddress } from "./address.js";

const CONNECT_TIMEOUT_MS = 10_000;

/** What of the platform's `WebSocket` is used here (the package is built without the DOM's types). */
interface Socket {
  readonly protocol: string;
  send(message: string): void;
  close(code?: number): void;
  onopen: (() => void) | null;
  onerror: (() => void) | null;
  onclose: ((event: { code: number }) => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
}

export interface BrowserSocketOptions {
  address: string;
  token: string;
  connectTimeoutMs?: number;
}

function transport(socket: Socket): Transport {
  const early: string[] = [];
  let receive: ((message: string) => void) | undefined;
  let ended: ((reason?: ApiError) => void) | undefined;
  let reason: ApiError | undefined;
  let closed = false;
  const end = (why: ApiError | undefined) => {
    if (closed) return;
    closed = true;
    reason = why;
    ended?.(why);
  };
  socket.onmessage = ({ data }) => {
    if (typeof data !== "string") return socket.close(1000);
    if (receive) receive(data);
    else early.push(data);
  };
  socket.onclose = ({ code }) => end(closeError(code));
  return {
    send(message) {
      if (closed) throw reason ?? new ApiError("transport", "the connection ended");
      if (new TextEncoder().encode(message).length > MESSAGE_LIMIT) {
        throw new ApiError("invalid_request", "the message is longer than 4 MiB", { retryable: false });
      }
      socket.send(message);
    },
    onMessage(listener) {
      receive = listener;
      for (const message of early.splice(0)) listener(message);
    },
    onClose(listener) {
      ended = listener;
      if (closed) listener(reason);
    },
    close() {
      socket.close(1000);
      end(undefined);
    },
  };
}

export function connectBrowserSocket(options: BrowserSocketOptions): Promise<Transport> {
  const target = parseAddress(options.address);
  const token = checkToken(options.token);
  const Platform = (globalThis as unknown as { WebSocket: new (url: string, protocols: string[]) => Socket }).WebSocket;
  return new Promise((resolve, reject) => {
    const socket = new Platform(target.url, ["lea.1", `lea.token.${token}`]);
    // A browser hides why: status and certificate look alike.
    const failed = () => {
      clearTimeout(timer);
      socket.onopen = socket.onerror = socket.onclose = null;
      socket.close();
      reject(new ApiError("transport", "cannot connect; the browser does not say why. Check the address, the token, "
        + "that this page is in the allowed web pages, and that the browser trusts the service's certificate"));
    };
    const timer = setTimeout(failed, options.connectTimeoutMs ?? CONNECT_TIMEOUT_MS);
    socket.onerror = failed;
    socket.onclose = failed;
    socket.onopen = () => {
      if (socket.protocol !== "lea.1") return failed();
      clearTimeout(timer);
      socket.onopen = socket.onerror = null;
      resolve(transport(socket));
    };
  });
}
