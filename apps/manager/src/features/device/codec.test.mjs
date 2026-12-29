// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { codecChoices, codecHint, usableCodec } from "./codec.ts";

const disabled = (encodable) => codecChoices(encodable).filter((item) => item.disabled).map((item) => item.value);

test("what this computer cannot encode is disabled", () => {
  assert.deepEqual(disabled(["h264"]), ["hevc", "av1"]);
  assert.deepEqual(disabled(["av1", "hevc", "h264"]), []);
  assert.deepEqual(disabled(null), []);
  assert.match(codecChoices(["h264"])[2].label, /HEVC — this computer cannot encode it/);
  assert.equal(codecChoices(["hevc", "h264"])[1].label, "Automatic (HEVC, H.264)");
  assert.equal(usableCodec("av1", ["h264"]), "h264");
  assert.equal(usableCodec("hevc", ["hevc", "h264"]), "hevc");
});

test("the hint warns about players only where a viewer could see nothing", () => {
  assert.doesNotMatch(codecHint("h264"), /sees nothing/);
  for (const codec of ["auto", "hevc", "av1"]) assert.match(codecHint(codec), /sees nothing/);
});
