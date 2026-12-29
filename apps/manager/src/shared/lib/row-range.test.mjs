// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { rowsInSight } from "./row-range.ts";

test("only the rows in sight are drawn, and a few beyond", () => {
  assert.deepEqual(rowsInSight(0, 640, 64, 1000), { from: 0, to: 16 });
  assert.deepEqual(rowsInSight(6400, 640, 64, 1000), { from: 94, to: 116 });
  assert.deepEqual(rowsInSight(63_360, 640, 64, 1000), { from: 984, to: 1000 });
});

test("a short or empty list, and one that has become shorter", () => {
  assert.deepEqual(rowsInSight(-100, 640, 64, 3), { from: 0, to: 3 });
  assert.deepEqual(rowsInSight(0, 640, 64, 0), { from: 0, to: 0 });
  assert.deepEqual(rowsInSight(6400, 640, 64, 5), { from: 5, to: 5 });
});
