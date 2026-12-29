// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Finding and starting the service. No real `luzd` runs here.

import assert from "node:assert/strict";
import childProcess from "node:child_process";
import { syncBuiltinESMExports } from "node:module";
import { afterEach, test } from "node:test";

import { Client, defaultEndpoint } from "../dist/index.js";
import { freshEndpoint } from "../testing/support.mjs";

const saved = { ...process.env };
afterEach(() => {
  for (const name of Object.keys(process.env)) if (!(name in saved)) delete process.env[name];
  Object.assign(process.env, saved);
});

test("takes LUZD_ENDPOINT, else the user's own endpoint", async () => {
  process.env.LUZD_ENDPOINT = "given";
  assert.equal(await defaultEndpoint(), "given");
  delete process.env.LUZD_ENDPOINT;
  if (process.platform === "win32") {
    assert.match(await defaultEndpoint(), /^\\\\\.\\pipe\\luzarix-emulator-S-1-[0-9-]+$/);
  }
});

test("says that luzd is not installed", async () => {
  delete process.env.LUZD_EXE;
  process.env.PATH = "";
  process.env.Path = "";
  await assert.rejects(Client.connect({ client: "test/1.0", endpoint: freshEndpoint(), connectTimeoutMs: 50 }),
    { kind: "transport", retryable: false, message: /not installed \(LUZD_EXE\)/ });
});

test("starts LUZD_EXE when nothing answers, outside of its process tree, and connects to it", async (context) => {
  const endpoint = freshEndpoint();
  process.env.LUZD_ENDPOINT = endpoint;
  process.env.LUZD_EXE = process.execPath;
  process.env.LUZD_FAKE = "1";
  process.env.NODE_OPTIONS = `--import=${new URL("../testing/fake-luzd.mjs", import.meta.url).href}`;
  // The fake is Node, which refuses a word it does not know.
  const { spawn } = childProcess;
  const started = [];
  context.mock.method(childProcess, "spawn", (program, args, options) => {
    started.push([program, args]);
    return spawn(program, [], options);
  });
  syncBuiltinESMExports();
  context.after(() => {
    context.mock.restoreAll();
    syncBuiltinESMExports();
  });
  const client = await Client.connect({ client: "test/1.0", connectTimeoutMs: 50 });
  assert.deepEqual(started, [[process.execPath, ["--background"]]]);
  assert.equal(client.hello.server, "fake/1");
  client.close();
});
