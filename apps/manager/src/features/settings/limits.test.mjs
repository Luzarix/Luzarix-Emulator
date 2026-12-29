// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { BOUND_WORDS, hostLine, profileName, sizeOf } from "./limits.ts";

test("the computer and a profile in words", () => {
  const limits = { memory_mib: 16384, processors: 12, performance_processors: 6, data_free_mib: 51200, profiles: [] };
  assert.equal(hostLine(limits), "16 GB memory · 12 processors (6 fast) · 50 GB free for devices");
  assert.match(hostLine({ ...limits, performance_processors: undefined, disk_write_mib_s: 900 }), /12 processors · .*writes 900 MB/);
  assert.equal(sizeOf({ cpus: 2, memory_mib: 3072 }), "2 CPU · 3 GB");
  assert.equal(profileName("testing"), "Testing");
  assert.equal(BOUND_WORDS.graphics_memory, "graphics memory");
});
