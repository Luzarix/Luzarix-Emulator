// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { cameraLabel, selectedSource, webcamInUse, webcamWaits } from "./camera.ts";

const state = (source, more = {}) => ({ ready: true, back: false, front: false, source, ...more });

test("the webcam is in use only while chosen and an app uses a camera", () => {
  assert.ok(webcamInUse(state("webcam", { front: true })));
  assert.ok(webcamInUse(state("webcam", { back: true })));
  assert.ok(!webcamInUse(state("image", { back: true })));
  assert.ok(!webcamInUse(state("webcam")));
  assert.ok(!webcamInUse(null));
});

test("the dot: the webcam is chosen and nothing uses it", () => {
  assert.ok(webcamWaits(state("webcam")));
  assert.ok(!webcamWaits(state("webcam", { back: true })));
  assert.ok(!webcamWaits(state("video")));
  assert.ok(!webcamWaits(null));
});

test("the label says what is wrong first", () => {
  assert.match(cameraLabel(null, true), /newer Android image/);
  assert.equal(cameraLabel(state("webcam", { problem: "taken", back: true }), false), "Camera · taken");
  assert.equal(cameraLabel(state("test_picture"), false), "Camera");
});

test("the list shows the webcam that was picked", () => {
  const webcams = [{ id: "a", name: "Cam" }, { id: "b", name: "Cam" }];
  assert.equal(selectedSource(state("webcam", { name: "Cam" }), webcams, "b"), "webcam:b");
  assert.equal(selectedSource(state("webcam", { name: "Cam" }), webcams, null), "webcam:a");
  assert.equal(selectedSource(state("webcam", { name: "Gone" }), webcams, "a"), "webcam");
  assert.equal(selectedSource(state("video", { name: "a.mp4" }), webcams, "a"), "video");
});
