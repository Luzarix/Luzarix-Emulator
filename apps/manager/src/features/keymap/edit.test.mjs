// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { assigned, moved, newItem, TYPES } from "./edit.ts";
import { problemOf } from "./keymap.ts";

test("every new item is valid once it has a key", () => {
  for (const { type } of TYPES) {
    const items = assigned([newItem(type)], 0, type === "stick" ? "up" : "key", "Space");
    assert.equal(problemOf({ format: "luz_keymap/1", package: "a.b", items }, ["BTN_A"]), null, type);
  }
});

test("a key moves from the item that had it", () => {
  const items = assigned([{ ...newItem("tap"), key: "Space" }, newItem("tap")], 1, "key", "Space");
  assert.deepEqual(items.map((item) => item.key), ["", "Space"]);
});

test("a dragged point stays on the picture", () => {
  assert.deepEqual(moved(newItem("tap"), "at", [1.4, -0.2]).at, [1, 0]);
});
