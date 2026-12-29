// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { keepCount, lastCount } from "./last-count.ts";

function storage(kept = {}) {
  return { getItem: (key) => kept[key] ?? null, setItem: (key, value) => void (kept[key] = value) };
}

test("the waiting page has as many places as the list had last", () => {
  const kept = storage();
  assert.equal(lastCount(kept), 3);
  for (const [count, places] of [[0, 0], [2, 2], [7, 7], [400, 12]]) {
    keepCount(kept, count);
    assert.equal(lastCount(kept), places);
  }
});

test("a spoilt or closed storage does not stop the page", () => {
  assert.equal(lastCount({ getItem: () => "many" }), 3);
  assert.equal(lastCount({ getItem: () => "-1" }), 3);
  const closed = { getItem: () => { throw new Error("closed"); }, setItem: () => { throw new Error("closed"); } };
  assert.equal(lastCount(closed), 3);
  keepCount(closed, 2);
});
