// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { baseCandidates, googleText, lacksAgent, madeOfText } from "./own-system.ts";

const made = { base: "ours", base_version: "1.0", system: "system.img.gz", build: "X1", notes: [] };

test("only a made image without the feature lacks the agent", () => {
  assert.equal(lacksAgent({ features: [] }), false, "an image from before the feature");
  assert.equal(lacksAgent({ made_of: made, features: ["guest_vulkan"] }), true);
  assert.equal(lacksAgent({ made_of: made }), true);
  assert.equal(lacksAgent({ made_of: made, features: ["agent"] }), false);
  assert.equal(lacksAgent(undefined), false);
});

test("a made image is no base, and says what it is made of", () => {
  assert.deepEqual(baseCandidates([{ id: "a" }, { id: "b", made_of: made }]), [{ id: "a" }]);
  assert.equal(madeOfText(made), "Made of system.img.gz (build X1) over ours 1.0");
});

test("what an image has of Google is said only when it has something", () => {
  assert.equal(googleText("none"), "");
  assert.equal(googleText("gapps"), "with Google services");
  assert.equal(googleText("microg"), "with microG");
  assert.equal(googleText("other"), "Google services: other");
});
