// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { endedMessage, failureText } from "./recovery.ts";

const stopped = { state: "stopped", cause: null, restart: null, error: null };

test("a restart names the cause of the end before it", () => {
  const report = { ...stopped, state: "starting", restart: { attempt: 1, of: 3, after_ms: 5000 } };
  assert.match(endedMessage(report, "A", "vm_failed").text, /virtual machine failed . starting again \(1 of 3\)/);
  assert.match(endedMessage(report, "A", undefined).text, /unexpectedly/);
});

test("a stop says why; an ordinary one says nothing", () => {
  assert.deepEqual(endedMessage({ ...stopped, cause: "not_responding" }, "A"), { text: "A: it stopped answering, the device stopped", error: true });
  assert.equal(endedMessage({ ...stopped, error: "no image" }, "A").text, "A: no image");
  assert.equal(endedMessage(stopped, "A"), null);
});

test("the card says why a device is off", () => {
  assert.equal(failureText({ ...stopped, cause: "gpu_lost" }), "The graphics card was reset");
  assert.equal(failureText({ ...stopped, error: "no image" }), "no image");
});
