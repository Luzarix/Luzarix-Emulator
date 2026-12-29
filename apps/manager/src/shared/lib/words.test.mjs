// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { plain } from "./words.ts";

test("marked words lose their marks", () => {
  assert.equal(plain("`guest-cpu` needs `cpus` of 2 or more"), "guest-cpu needs cpus of 2 or more");
  assert.equal(plain("``gpu`` is off"), "gpu is off");
});

test("a mark that stands alone and plain text stay", () => {
  assert.equal(plain("a ` b"), "a ` b");
  assert.equal(plain("first `\nsecond `"), "first `\nsecond `");
  assert.equal(plain("The disk is full"), "The disk is full");
});
