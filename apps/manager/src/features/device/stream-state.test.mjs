// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { streamLabel } from "./stream-state.ts";

test("the label says whether the sound is in, and why not", () => {
  const live = { id: "s", state: "live", frames: 5, hardware: true };
  assert.match(streamLabel({ ...live, sound: true }), /with sound/);
  assert.match(streamLabel({ ...live, sound: false, sound_error: "the server refused it" }), /no sound: the server refused it/);
  assert.doesNotMatch(streamLabel({ ...live, sound: false }), /sound/);
  assert.match(streamLabel(null), /WHIP/);
  assert.match(streamLabel({ ...live, codec: "hevc" }), / · HEVC · /);
});
