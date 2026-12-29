// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { atLeast, automaticSize } from "./sizes.ts";

const limits = { profiles: [{ profile: "testing", cpus: 2, memory_mib: 3072 }] };
const defaults = { cpu_limit: 8, cpus: 4, memory_mib: 4096 };

test("the computer's size comes before the profile's", () => {
  assert.deepEqual(automaticSize(limits, defaults, "testing"), { cpus: 2, memory_mib: 3072 });
  assert.deepEqual(automaticSize(undefined, defaults, "testing"), { cpus: 4, memory_mib: 4096 });
  assert.deepEqual(automaticSize(undefined, null, "testing"), { cpus: undefined, memory_mib: undefined });
});

test("a need is written only when the automatic size is below it", () => {
  assert.equal(atLeast(undefined, 4, 4), undefined);
  assert.equal(atLeast(undefined, 2, 4), 4);
  assert.equal(atLeast(6, 2, 4), 6);
  assert.equal(atLeast(2, 4, 4), 4);
  assert.equal(atLeast(undefined, undefined, 4), 4);
});
