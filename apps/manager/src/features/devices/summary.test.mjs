// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { countDevices, hasFailed, imageName } from "./summary.ts";

const device = (state, suspended = false) => ({ status: { state, cause: null, error: null }, suspended });

test("counts what runs, starts and sleeps", () => {
  const devices = [device("running"), device("booting"), device("stopping"), device("stopped"), device("stopped", true)];
  assert.deepEqual(countDevices(devices), { running: 1, starting: 1, asleep: 1, all: 5 });
});

test("names an image by its Android, with the version only between two of them", () => {
  const first = { id: "a", android: "17", version: "1" };
  const second = { id: "b", android: "17", version: "2" };
  assert.equal(imageName("a", [first]), "Android 17");
  assert.equal(imageName("b", [first, second]), "Android 17 · 2");
  assert.equal(imageName("gone", [first]), "gone");
});

test("a device that ended on its own has failed, one that was stopped has not", () => {
  assert.equal(hasFailed(device("stopped").status), false);
  assert.equal(hasFailed({ ...device("stopped").status, cause: "gpu_lost" }), true);
  assert.equal(hasFailed({ ...device("running").status, error: "old" }), false);
});
