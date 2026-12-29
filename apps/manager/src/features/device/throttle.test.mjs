// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { throttled } from "./throttle.ts";

test("a dragged slider sends at most ten times a second, and its last value", (context) => {
  context.mock.timers.enable({ apis: ["setTimeout", "Date"], now: 1000 });
  const sent = [];
  const send = throttled((value) => sent.push(value), 100);
  // A change every 10 ms for one second.
  for (let step = 1; step <= 100; step++) {
    send(step);
    context.mock.timers.tick(10);
  }
  context.mock.timers.tick(200);
  assert.equal(sent[0], 1);
  assert.equal(sent.at(-1), 100);
  assert.ok(sent.length <= 11, `${sent.length} calls`);
});
