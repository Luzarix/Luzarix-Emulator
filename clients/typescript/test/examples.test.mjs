// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Every exchange of `docs/examples/api-*.json`, replayed: the client makes the calls, a scripted service sends
// what the example's server sends.

import assert from "node:assert/strict";
import { test } from "node:test";

import { ApiError, Client } from "../dist/index.js";
import { examples } from "../testing/examples.mjs";
import { scriptedService } from "../testing/support.mjs";

async function replay(context, script) {
  const [opening, opened, ...rest] = script;
  assert.equal(opening.message.method, "session.hello");
  let peer;
  let accepted;
  const connected = new Promise((resolve) => (accepted = resolve));
  const service = await scriptedService((it) => accepted((peer = it)), { helloAnswer: null });
  context.after(service.close);
  const events = [];
  let arrived = () => {};
  const { client: name, events: listed, versions } = opening.message.params;
  const connecting = Client.connect({ client: name, events: listed, endpoint: service.endpoint,
    onEvent: (method, params) => {
      events.push({ method, params });
      arrived();
    } });
  await connected;
  const hello = await peer.next();
  assert.equal(hello.params.client, name);
  assert.deepEqual(hello.params.events, listed);
  for (const version of versions) assert.ok(hello.params.versions.includes(version), version);
  peer.send({ id: hello.id, result: opened.message.result });
  const client = await connecting;
  context.after(() => client.close());
  assert.deepEqual(client.hello, opened.message.result);

  const calls = new Map();
  for (const { from, message } of rest) {
    if (from === "client") {
      const options = { requestId: message.request_id, timeoutMs: 5000 };
      const outcome = client.call(message.method, message.params, options)
        .then((result) => ({ result }), (error) => ({ error }));
      const sent = await peer.next();
      assert.equal(sent.method, message.method);
      assert.deepEqual(sent.params, message.params, message.method);
      if (message.request_id) assert.equal(sent.request_id, message.request_id);
      calls.set(message.id, { id: sent.id, outcome });
    } else if (message.method) {
      const next = new Promise((resolve) => (arrived = resolve));
      peer.event(message.method, message.params);
      await next;
      assert.deepEqual(events.shift(), { method: message.method, params: message.params });
    } else {
      const call = calls.get(message.id);
      assert.ok(call, `no request ${message.id}`);
      calls.delete(message.id);
      peer.send({ ...message, id: call.id });
      const { result, error } = await call.outcome;
      if (message.error) {
        assert.ok(error instanceof ApiError, String(error));
        assert.equal(error.kind, message.error.data.kind);
        assert.equal(error.code, message.error.code);
        assert.deepEqual(error.data, message.error.data);
      } else {
        assert.equal(error, undefined);
        assert.deepEqual(result, message.result);
      }
    }
  }
  assert.equal(calls.size, 0, "every request is answered");
}

for (const { name, script } of examples()) {
  test(`replays ${name}`, (context) => replay(context, script));
}
