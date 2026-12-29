// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Calls, events, errors and the session against a scripted service.

import assert from "node:assert/strict";
import { test } from "node:test";

import { defaultTimeoutMs } from "../dist/connection.js";
import { API_VERSIONS, ApiError, Client, MESSAGE_LIMIT } from "../dist/index.js";
import { freshEndpoint, hello, scriptedService } from "../testing/support.mjs";

const failure = (kind, extra = {}) => (error) => {
  assert.ok(error instanceof ApiError, String(error));
  assert.equal(error.kind, kind);
  for (const [name, value] of Object.entries(extra)) assert.deepEqual(error[name], value, name);
  return true;
};

async function session(context, serve, options = {}) {
  const service = await scriptedService(serve);
  context.after(service.close);
  const client = await Client.connect({ client: "test/1.0", endpoint: service.endpoint, start: false, ...options });
  context.after(() => client.close());
  return client;
}

test("opens the session with every version and the listed events", async (context) => {
  let request;
  const service = await scriptedService(async (peer) => {
    request = await peer.next();
    peer.send({ id: request.id, result: hello() });
  }, { helloAnswer: null });
  context.after(service.close);
  const client = await Client.connect({ client: "test/1.0", endpoint: service.endpoint, events: ["device.state"] });
  context.after(() => client.close());
  assert.equal(request.method, "session.hello");
  assert.deepEqual(request.params, { client: "test/1.0", versions: API_VERSIONS, events: ["device.state"] });
  assert.ok(request.request_id.length <= 64);
  assert.equal(client.hello.server, "luzd/0.1.0");
});

test("matches answers by id in any order and fills in empty params", async (context) => {
  const seen = [];
  const client = await session(context, async (peer) => {
    const first = await peer.next();
    const second = await peer.next();
    seen.push(first, second);
    peer.send({ id: second.id, result: { second: true } });
    peer.send({ id: first.id, result: { first: true } });
  });
  const answers = await Promise.all([
    client.call("devices.list"),
    client.call("catalog.list", undefined, { requestId: "mine" }),
  ]);
  assert.deepEqual(answers, [{ first: true }, { second: true }]);
  assert.ok(!("params" in seen[0]));
  assert.deepEqual(seen[1].params, {});
  assert.equal(seen[1].request_id, "mine");
});

test("turns the service's error into ApiError", async (context) => {
  const client = await session(context, async (peer) => {
    const request = await peer.next();
    peer.send({ id: request.id, error: { code: -32010, message: "Created by another client",
      data: { kind: "force_required", retryable: false, detail: "luzarix-engine" } } });
  });
  await assert.rejects(client.call("devices.delete", { device: "Phone" }),
    failure("force_required", { code: -32010, retryable: false, detail: "luzarix-engine" }));
});

test("times out, and waits without a limit for a pull", async (context) => {
  const client = await session(context, async (peer) => {
    await peer.next();
    const pull = await peer.next();
    peer.event("pull.progress", { item: "other@1", kind: "image", stage: "download", percent: 1, bytes: 1, total: 9 });
    peer.event("pull.progress", { item: "android@2", kind: "image", stage: "download", percent: 5, bytes: 5,
      total: 9 });
    setTimeout(() => peer.send({ id: pull.id, result: { id: "android" } }), 80);
  }, { events: ["pull.progress"] });
  await assert.rejects(client.call("devices.list", undefined, { timeoutMs: 30 }), failure("timeout"));
  const progress = [];
  const image = await client.imagePull("android", undefined, { onProgress: (p) => progress.push(p.percent) });
  assert.equal(image.id, "android");
  assert.deepEqual(progress, [5]);
});

test("waits longer for calls that copy a disk or boot an image", () => {
  assert.equal(defaultTimeoutMs("devices.list"), 120_000);
  assert.equal(defaultTimeoutMs("devices.create"), 1_200_000);
  assert.equal(defaultTimeoutMs("images.prepare"), null);
});

test("hands out events, to listeners and to waitFor", async (context) => {
  const all = [];
  const client = await session(context, async (peer) => {
    peer.event("device.removed", { device: "early", by: "x" });
    const request = await peer.next();
    peer.event("device.state", { device: "a", state: "booting" });
    peer.event("device.state", { device: "a", state: "running", boot_ms: 5 });
    peer.send({ id: request.id, result: {} });
  }, { onEvent: (name) => all.push(name) });
  client.onEvent(() => { throw new Error("a listener that fails"); });
  const states = [];
  const stop = client.on("device.state", (change) => states.push(change.state));
  const running = client.waitFor("device.state", (change) => change.state === "running", 2000);
  await client.call("devices.start", { device: "a" });
  assert.equal((await running).boot_ms, 5);
  stop();
  assert.deepEqual(states, ["booting", "running"]);
  assert.deepEqual(all, ["device.removed", "device.state", "device.state"]);
  await assert.rejects(client.waitFor("device.added", undefined, 20), failure("timeout"));
});

test("passes LVMP calls through device.call", async (context) => {
  const seen = [];
  const client = await session(context, async (peer) => {
    for (const result of [{}, { frames: 1 }]) {
      const request = await peer.next();
      seen.push(request.params);
      peer.send({ id: request.id, result });
    }
  });
  await client.deviceCall("Phone", "input.key", { key: "KEY_HOMEPAGE", action: "press" });
  assert.deepEqual(await client.deviceCall("Phone", "display.frames"), { frames: 1 });
  assert.deepEqual(seen, [
    { device: "Phone", method: "input.key", params: { key: "KEY_HOMEPAGE", action: "press" } },
    { device: "Phone", method: "display.frames" },
  ]);
});

test("rejects what is pending when the connection ends", async (context) => {
  const client = await session(context, async (peer) => {
    await peer.next();
    peer.socket.destroy();
  });
  const event = client.waitFor("device.added", undefined, null);
  await Promise.all([
    assert.rejects(client.call("devices.list"), failure("transport", { retryable: true })),
    assert.rejects(event, failure("transport")),
  ]);
  await client.closed;
  await assert.rejects(client.call("devices.list"), failure("transport"));
  await assert.rejects(client.waitFor("device.added"), failure("transport"));
});

test("refuses a message longer than the limit", async (context) => {
  const client = await session(context, () => {});
  await assert.rejects(client.deviceCall("Phone", "input.text", { text: "x".repeat(MESSAGE_LIMIT) }),
    failure("invalid_request"));
});

test("joins a message that arrives in pieces, inside a character too", async (context) => {
  const client = await session(context, async (peer) => {
    const request = await peer.next();
    const bytes = Buffer.from(`${JSON.stringify({ id: request.id, result: { name: "Телефон" } })}\n`);
    const cut = bytes.indexOf(Buffer.from("Т")) + 1;
    peer.socket.write(bytes.subarray(0, cut));
    setTimeout(() => peer.socket.write(bytes.subarray(cut)), 20);
  });
  assert.deepEqual(await client.call("devices.get", { device: "a" }), { name: "Телефон" });
});

test("refuses a service of an incompatible version with a plain message", async (context) => {
  for (const helloAnswer of [
    { error: { code: -32006, message: "no common version", data: { kind: "incompatible", retryable: false } } },
    { result: hello("2.0") },
  ]) {
    const service = await scriptedService(undefined, { helloAnswer });
    context.after(service.close);
    await assert.rejects(Client.connect({ client: "test/1.0", endpoint: service.endpoint }), (error) => {
      assert.match(error.message, /update the older of the two/);
      return failure("incompatible", { retryable: false })(error);
    });
  }
});

test("says that nothing answers when it may not start the service", async () => {
  await assert.rejects(
    Client.connect({ client: "test/1.0", endpoint: freshEndpoint(), start: false, connectTimeoutMs: 100 }),
    failure("transport"));
});
