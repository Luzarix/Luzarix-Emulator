// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { isPulling, reduce, remaining } from "./pull-state.ts";

const item = "a@1";
const progress = (stage, percent) => ({ type: "progress", progress: { item, stage, percent } });
const failed = (kind) => ({ type: "failed", item, error: { kind, message: "m", address: "https://x" } });

test("a pull goes from started to done and a late report is ignored", () => {
  let states = reduce({}, { type: "started", item });
  states = reduce(states, progress("download", 40));
  assert.equal(states[item].progress.percent, 40);
  assert.equal(states[item].elsewhere, false);
  assert.equal(isPulling(states), true);
  states = reduce(states, { type: "done", item });
  assert.deepEqual(reduce(states, progress("unpack", 99)), states);
});

test("cancelled, failed and busy are told apart", () => {
  assert.equal(reduce({}, failed("cancelled"))[item].status, "cancelled");
  assert.deepEqual(reduce({}, failed("download"))[item], { status: "failed", message: "m", address: "https://x" });
  assert.equal(reduce({}, failed("busy"))[item].elsewhere, true);
});

test("a pull started elsewhere is followed to its end", () => {
  let states = reduce({}, progress("download", 5));
  assert.equal(states[item].elsewhere, true);
  states = reduce(states, progress("install", 100));
  assert.equal(states[item].status, "done");
});

test("what is done is not pulled again, the order stays", () => {
  const items = [
    { id: "r", version: "1" },
    { id: "i", version: "2" },
  ];
  assert.deepEqual(remaining(items, {}), items);
  assert.deepEqual(remaining(items, { "r@1": { status: "done" } }), [items[1]]);
});
