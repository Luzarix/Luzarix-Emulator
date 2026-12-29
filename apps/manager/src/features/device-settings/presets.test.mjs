// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { mostHz, refreshChoices } from "./presets.ts";

test("a large screen cannot have the highest refresh rates", () => {
  assert.deepEqual(refreshChoices(720, 1280), [30, 60, 90, 120]);
  assert.deepEqual(refreshChoices(1080, 2400), [30, 60, 90, 120]);
  assert.deepEqual(refreshChoices(2160, 3840), [30, 60]);
  assert.ok(mostHz(2160, 3840) >= 60);
  assert.deepEqual(refreshChoices(undefined, 1280), [30, 60, 90, 120]);
});
