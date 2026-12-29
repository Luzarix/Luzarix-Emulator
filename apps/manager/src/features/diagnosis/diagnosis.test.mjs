// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { asked, busyText } from "./diagnosis.ts";

test("a stopped device records no trace", () => {
  assert.deepEqual(asked({ trace: true, memory: true }, false), { trace: false, memory: true });
  assert.deepEqual(asked({ trace: true, memory: false }, true), { trace: true, memory: false });
});

test("the busy state says what happens", () => {
  assert.match(busyText({ trace: true, memory: false }), /10 seconds/);
  assert.doesNotMatch(busyText({ trace: false, memory: false }), /seconds/);
});
