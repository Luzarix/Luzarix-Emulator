// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { freeName, nameProblem, refusedStart } from "./saving.ts";

test("snapshot names", () => {
  assert.equal(nameProblem("after-login_2.0"), null);
  for (const name of ["", "-a", "two words", "a".repeat(65)]) assert.ok(nameProblem(name), name);
  assert.equal(freeName([]), "snapshot-1");
  assert.equal(freeName(["snapshot-2"]), "snapshot-3");
});

test("a refused saved state is told while the device is on", () => {
  const device = (state, refused) => ({ name: "Phone", status: { state }, restored: refused ? { resumed: false, refused } : { resumed: true } });
  assert.equal(refusedStart(device("booting", "the layers changed")), "Phone: Android was started anew: the layers changed");
  assert.equal(refusedStart(device("stopped", "the layers changed")), null);
  assert.equal(refusedStart(device("running")), null);
});
