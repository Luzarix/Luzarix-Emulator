// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { baseText, contents, noteLine, progressText, recipeLayers, usedBy } from "./recipe-view.ts";

const report = { name: "Mine", problems: [], warnings: [], apps: [], files: 0, removed: [], scripts: [], setup: [], size_bytes: 0 };
const layer = (id, at, recipe) => ({ id, added_at_ms: at, recipe, arch: "x86_64", api_level: 37 });

test("a refusal names its line and member", () => {
  assert.equal(noteLine({ line: 5, member: "files[0].to", message: "no" }), "recipe.json:5: files[0].to: no");
  assert.equal(noteLine({ line: 1, member: "", message: "not JSON" }), "recipe.json:1: not JSON");
});

test("only what the layer holds is listed, scripts as root", () => {
  assert.deepEqual(contents(report), []);
  const parts = contents({ ...report, files: 1, scripts: ["a.sh"], setup: ["apps"] });
  assert.deepEqual(parts.map((part) => part.label), ["Files", "Done by the device at its start", "Scripts, run as root in the device"]);
  assert.deepEqual(parts[1].items, ["apps for the user"]);
});

test("progress, layers from recipes, their base and use", () => {
  assert.equal(progressText(null), "Waiting for the service…");
  assert.equal(progressText({ stage: "read", percent: 40 }), "Reading the files · 40%");
  const made = recipeLayers([layer("old", 1, {}), layer("google", 3), layer("new", 2, {})]);
  assert.deepEqual(made.map((item) => item.id), ["new", "old"]);
  assert.equal(baseText(made[0], [{ arch: "x86_64", api_level: 37, android: "17" }]), "Android 17 · x86_64");
  assert.equal(baseText(made[0], []), "API 37 · x86_64");
  const images = [{ id: "a", arch: "x86_64", api_level: 37, android: "17" }, { id: "b", arch: "x86_64", api_level: 37, android: "17.1" }];
  assert.equal(baseText(layer("of b", 1, { image: "b" }), images), "Android 17.1 · x86_64 · b");
  assert.equal(baseText(layer("of c", 1, { image: "c" }), []), "API 37 · x86_64 · c");
  assert.equal(usedBy(0), "not used");
  assert.equal(usedBy(1), "used by 1 device");
});
