// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The network transport against a scripted WebSocket service on loopback: the session, refusals, lost connections.

import assert from "node:assert/strict";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { test } from "node:test";

import { WebSocketServer } from "ws";

import { Client as BrowserClient } from "../dist/browser.js";
import { ApiError, Client } from "../dist/index.js";
import { hello } from "../testing/support.mjs";

const TOKEN = `luz_${"ab".repeat(32)}`;
const platformWebSocket = typeof globalThis.WebSocket === "function" ? false : "this Node has no WebSocket";

/** A service that answers `session.hello` itself and hands every other request to `serve`. */
async function service(context, serve = () => {}, { status } = {}) {
  const seen = { headers: [], requests: [] };
  const http = createServer();
  const sockets = new WebSocketServer({ noServer: true,
    handleProtocols: (offered) => (offered.has("lea.1") ? "lea.1" : false) });
  http.on("upgrade", (request, socket, head) => {
    seen.headers.push(request.headers);
    if (status) return socket.end(`HTTP/1.1 ${status} No\r\nContent-Length: 0\r\n\r\n`);
    sockets.handleUpgrade(request, socket, head, (peer) => peer.on("message", (data) => {
      const message = JSON.parse(data);
      seen.requests.push(message);
      const send = (answer) => peer.send(JSON.stringify({ jsonrpc: "2.0", ...answer }));
      if (message.method === "session.hello") send({ id: message.id, result: hello() });
      else serve(message, send, peer);
    }));
  });
  http.listen(0, "127.0.0.1");
  await once(http, "listening");
  context.after(() => {
    for (const peer of sockets.clients) peer.terminate();
    http.close();
  });
  return { address: `ws://127.0.0.1:${http.address().port}`, seen };
}

const failure = (kind, pattern) => (error) => {
  assert.ok(error instanceof ApiError, String(error));
  assert.equal(error.kind, kind, error.message);
  assert.match(error.message, pattern);
  assert.ok(!error.message.includes(TOKEN) && !String(error.stack).includes(TOKEN), "the token is in the error");
  return true;
};

const answer = (message, send) => {
  send({ method: "device.state", params: { state: "running" } });
  if (message.method === "devices.list") send({ id: message.id, result: { devices: [] } });
  else send({ id: message.id, error: { code: -32004, message: "no device",
    data: { kind: "not_found", retryable: false } } });
};

const entries = [["Node", Client, false], ["browser", BrowserClient, platformWebSocket]];
for (const [name, Entry, skip] of entries) {
  test(`${name}: the same calls, events and errors as over the pipe`, { skip }, async (context) => {
    const { address, seen } = await service(context, answer);
    const events = [];
    const client = await Entry.connectNetwork({ client: "test/1.0", address, token: TOKEN,
      events: ["device.state"], onEvent: (event) => events.push(event) });
    context.after(() => client.close());
    assert.deepEqual(await client.call("devices.list"), { devices: [] });
    await assert.rejects(client.call("devices.get", { device: "x" }), failure("not_found", /no device/));
    assert.ok(events.includes("device.state"));
    const [headers] = seen.headers;
    if (name === "Node") assert.equal(headers.authorization, `Bearer ${TOKEN}`);
    else assert.equal(headers["sec-websocket-protocol"].replaceAll(" ", ""), `lea.1,lea.token.${TOKEN}`);
  });

  test(`${name}: a lost connection ends the calls with what to do`, { skip }, async (context) => {
    const { address } = await service(context, (message, _send, peer) =>
      (message.method === "devices.list" ? peer.terminate() : peer.close(1009)));
    for (const [method, pattern] of [["devices.list", /connect again/], ["catalog.list", /1009/]]) {
      const client = await Entry.connectNetwork({ client: "test/1.0", address, token: TOKEN });
      await assert.rejects(client.call(method), failure("transport", pattern));
      await assert.rejects(client.call("devices.list"), failure("transport", pattern));
    }
  });
}

for (const [status, kind, pattern] of [[401, "unauthorized", /token/], [403, "forbidden", /origins|web pages/],
  [404, "transport", /404/]]) {
  test(`status ${status} is an error that says what to do`, async (context) => {
    const { address } = await service(context, () => {}, { status });
    await assert.rejects(Client.connectNetwork({ client: "test/1.0", address, token: TOKEN }), failure(kind, pattern));
  });
}

test("refuses before connecting: plain text beyond loopback, a token in the address, a bad token", async () => {
  for (const [address, token] of [["ws://192.0.2.20:7440", TOKEN], [`wss://192.0.2.20:7440/?t=${TOKEN}`, TOKEN],
    [`wss://u:${TOKEN}@192.0.2.20:7440`, TOKEN], ["192.0.2.20", TOKEN], ["127.0.0.1:1", `${TOKEN} x`]]) {
    for (const Entry of [Client, BrowserClient]) {
      await assert.rejects(async () => Entry.connectNetwork({ client: "test/1.0", address, token }),
        failure("invalid_request", /./), address);
    }
  }
});

test("the browser entry imports no Node module and no package", () => {
  const queue = [new URL("../dist/browser.js", import.meta.url).href];
  for (const url of queue) {
    const statements = /^(?:import|export)\b[^;"(=]*?\bfrom\s+"([^"]+)"/gm;
    for (const [, name] of readFileSync(new URL(url), "utf8").matchAll(statements)) {
      assert.ok(name.startsWith("."), `${url} imports ${name}`);
      const next = new URL(name, url).href;
      if (!queue.includes(next)) queue.push(next);
    }
  }
  assert.ok(queue.length > 5, `only ${queue.length} modules found`);
});
