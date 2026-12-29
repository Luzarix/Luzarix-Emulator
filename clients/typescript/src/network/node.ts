// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The network transport of Node: a WebSocket (`ws`) with the token in the `Authorization` header.

import WebSocket, { type ClientOptions } from "ws";

import { ApiError } from "../errors.js";
import { MESSAGE_LIMIT, type Transport } from "../link.js";
import { checkToken, closeError, parseAddress, statusError } from "./address.js";
import { connectTls, type NodeCertificate } from "./certificate.js";

const CONNECT_TIMEOUT_MS = 10_000;
/** The service sends a ping every 30 s: this long without anything and it is gone. */
const SILENCE_MS = 90_000;
const CLOSE_WAIT_MS = 1_000;

export interface WsOptions {
  address: string;
  token: string;
  certificate?: NodeCertificate;
  connectTimeoutMs?: number;
}

class WsTransport implements Transport {
  readonly #socket: WebSocket;
  readonly #silence: NodeJS.Timeout;
  #early: string[] = [];
  #listener: ((message: string) => void) | undefined;
  #closeListener: ((reason?: ApiError) => void) | undefined;
  #reason: ApiError | undefined;
  #closed = false;

  constructor(socket: WebSocket) {
    this.#socket = socket;
    this.#silence = setTimeout(() => socket.terminate(), SILENCE_MS);
    socket.on("ping", () => this.#silence.refresh());
    socket.on("message", (data, isBinary) => {
      this.#silence.refresh();
      if (isBinary) return this.close();
      const message = data.toString();
      if (this.#listener) this.#listener(message);
      else this.#early.push(message);
    });
    socket.on("error", () => {});
    socket.once("close", (code) => this.#end(closeError(code)));
  }

  send(message: string): void {
    if (this.#closed) throw this.#reason ?? new ApiError("transport", "the connection ended");
    if (Buffer.byteLength(message) > MESSAGE_LIMIT) {
      throw new ApiError("invalid_request", "the message is longer than 4 MiB", { retryable: false });
    }
    this.#socket.send(message);
  }

  onMessage(listener: (message: string) => void): void {
    this.#listener = listener;
    for (const message of this.#early.splice(0)) listener(message);
  }

  onClose(listener: (reason?: ApiError) => void): void {
    this.#closeListener = listener;
    if (this.#closed) listener(this.#reason);
  }

  close(): void {
    if (this.#closed) return;
    this.#socket.close(1000);
    setTimeout(() => this.#socket.terminate(), CLOSE_WAIT_MS).unref();
    this.#end(undefined);
  }

  #end(reason: ApiError | undefined): void {
    if (this.#closed) return;
    this.#closed = true;
    this.#reason = reason;
    clearTimeout(this.#silence);
    this.#closeListener?.(reason);
  }
}

/** Connects and authenticates; the session is opened by the caller. */
export async function connectWs(options: WsOptions): Promise<Transport> {
  const target = parseAddress(options.address);
  const token = checkToken(options.token);
  if (!target.tls && options.certificate) {
    throw new ApiError("invalid_request", "a certificate needs wss://", { retryable: false });
  }
  const timeoutMs = options.connectTimeoutMs ?? CONNECT_TIMEOUT_MS;
  const settings: ClientOptions = { headers: { Authorization: `Bearer ${token}` }, maxPayload: MESSAGE_LIMIT,
    perMessageDeflate: false, handshakeTimeout: timeoutMs };
  if (target.tls) {
    const secured = await connectTls(target, options.certificate, timeoutMs);
    settings.createConnection = () => secured;
  }
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(target.url, settings);
    const failed = (error: Error) => reject(new ApiError("transport", `cannot connect: ${error.message}. Check `
      + "address and port; the service also closes connections above its limit", { cause: error }));
    socket.once("error", failed);
    socket.once("unexpected-response", (request, response) => {
      reject(statusError(response.statusCode ?? 0));
      socket.off("error", failed);
      socket.on("error", () => {});
      request.destroy();
    });
    socket.once("open", () => {
      socket.off("error", failed);
      resolve(new WsTransport(socket));
    });
  });
}
