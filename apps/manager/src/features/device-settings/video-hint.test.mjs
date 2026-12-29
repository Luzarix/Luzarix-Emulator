// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { videoHint } from "./video-hint.ts";

test("the hint names what the graphics card decodes, or why nothing", () => {
  assert.equal(videoHint(null), undefined);
  assert.equal(videoHint({}), undefined);
  assert.match(videoHint({ codecs: ["avc", "hevc"] }), /decodes H\.264, HEVC video/);
  assert.match(videoHint({ codecs: [] }), /none of the video formats/);
  assert.match(videoHint({ problem: "no Vulkan video" }), /no video here: no Vulkan video/);
  assert.match(videoHint({ codecs: ["av1"], problem: "the decoder ended" }), /AV1.*Last problem: the decoder ended/);
});
