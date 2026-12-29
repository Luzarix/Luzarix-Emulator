// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The local channel: whole JSON messages framed as lines.

import { connect, type Socket } from "node:net";
import { StringDecoder } from "node:string_decoder";
import { setTimeout as sleep } from "node:timers/promises";

import { ApiError } from "./errors.js";
import { MESSAGE_LIMIT, type Transport } from "./link.js";

export { MESSAGE_LIMIT, type Transport };

const RETRY_MS = 50;
const NOT_THERE = new Set(["ENOENT", "ECONNREFUSED", "EBUSY", "EAGAIN"]);

/** The local channel: a named pipe on Windows, a Unix socket elsewhere. */
class LocalTransport implements Transport {
  readonly #socket: Socket;
  readonly #decoder = new StringDecoder("utf8");
  #partial = "";
  #early: string[] = [];
  #listener: ((message: string) => void) | undefined;
  #closeListener: (() => void) | undefined;
  #closed = false;

  constructor(socket: Socket) {
    this.#socket = socket;
    socket.on("data", (chunk) => this.#receive(this.#decoder.write(chunk as Buffer)));
    socket.on("error", () => this.close());
    socket.on("close", () => this.close());
  }

  send(message: string): void {
    if (this.#closed) throw new ApiError("transport", "the connection ended");
    const line = `${message}\n`;
    if (Buffer.byteLength(line) > MESSAGE_LIMIT) {
      throw new ApiError("invalid_request", "the message is longer than 4 MiB", { retryable: false });
    }
    this.#socket.write(line);
  }

  onMessage(listener: (message: string) => void): void {
    this.#listener = listener;
    for (const message of this.#early.splice(0)) listener(message);
  }

  onClose(listener: () => void): void {
    this.#closeListener = listener;
    if (this.#closed) listener();
  }

  close(): void {
    if (this.#closed) return;
    this.#closed = true;
    this.#socket.destroy();
    this.#closeListener?.();
  }

  #receive(text: string): void {
    const lines = (this.#partial + text).split("\n");
    this.#partial = lines.pop() ?? "";
    if (this.#partial.length > MESSAGE_LIMIT) return this.close();
    for (const line of lines) {
      if (this.#listener) this.#listener(line);
      else this.#early.push(line);
    }
  }
}

function open(path: string): Promise<Socket> {
  return new Promise((resolve, reject) => {
    const socket = connect(path);
    socket.once("error", reject);
    socket.once("connect", () => {
      socket.off("error", reject);
      resolve(socket);
    });
  });
}

/** Opens the endpoint, retrying while it does not exist or is busy; `undefined` after `timeoutMs`. */
export async function connectLocal(path: string, timeoutMs: number): Promise<Transport | undefined> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    try {
      return new LocalTransport(await open(path));
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code ?? "";
      if (!NOT_THERE.has(code)) {
        throw new ApiError("transport", `cannot connect to ${path}: ${(error as Error).message}`, { cause: error });
      }
      if (Date.now() >= deadline) return undefined;
      await sleep(RETRY_MS);
    }
  }
}
