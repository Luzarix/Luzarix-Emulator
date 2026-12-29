// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// A scripted service for the tests: a real pipe (or socket) that answers as a test says.

import { once } from "node:events";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

let count = 0;

export function freshEndpoint() {
  const name = `lea-ts-test-${process.pid}-${Date.now().toString(36)}-${count++}`;
  return process.platform === "win32" ? `\\\\.\\pipe\\${name}` : join(tmpdir(), `${name}.sock`);
}

export const hello = (version = "1.9") =>
  ({ version, server: "luzd/0.1.0", client: "test", methods: ["session.hello"], events: [] });

/** One accepted connection: what the client sent, and a way to answer. */
class Peer {
  #received = [];
  #waiting = [];

  constructor(socket) {
    this.socket = socket;
    createInterface({ input: socket }).on("line", (line) => {
      const message = JSON.parse(line);
      const waiter = this.#waiting.shift();
      if (waiter) waiter(message);
      else this.#received.push(message);
    });
    socket.on("error", () => {});
  }

  next() {
    const message = this.#received.shift();
    return message ? Promise.resolve(message) : new Promise((resolve) => this.#waiting.push(resolve));
  }

  send(message) {
    this.socket.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  }

  event(method, params) {
    this.send({ method, params });
  }
}

/**
 * A service at a fresh endpoint. `serve(peer)` runs for each connection; without `respond` of its own it gets
 * the peer right after `session.hello` was answered.
 */
export async function scriptedService(serve = () => {}, { helloAnswer = { result: hello() } } = {}) {
  const endpoint = freshEndpoint();
  const sockets = new Set();
  const server = createServer((socket) => {
    sockets.add(socket);
    socket.once("close", () => sockets.delete(socket));
    const peer = new Peer(socket);
    void (async () => {
      if (helloAnswer) {
        const request = await peer.next();
        peer.send({ id: request.id, ...helloAnswer });
      }
      await serve(peer);
    })();
  });
  server.listen(endpoint);
  await once(server, "listening");
  const close = () => {
    for (const socket of sockets) socket.destroy();
    return new Promise((resolve) => server.close(resolve));
  };
  return { endpoint, close };
}
