// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { failureText, preparedChoice, preparedParam, preparedView, progressView, reduce } from "./prepare-state.ts";

const progress = (stage, percent) => ({ image: "a", version: "1", stage, percent });
const failed = (kind) => ({ type: "failed", image: "a", error: { kind, message: "m" } });

test("a preparation is followed from the start to its end", () => {
  let states = reduce({}, { type: "started", image: "a" });
  assert.deepEqual(states.a, { progress: null });
  states = reduce(states, { type: "progress", progress: progress("boot", 40) });
  assert.equal(states.a.progress.percent, 40);
  assert.equal(reduce(states, { type: "started", image: "a" }).a.progress.percent, 40);
  assert.deepEqual(reduce(states, { type: "ended", image: "a" }), {});
});

test("a preparation this window did not ask for shows from its next event", () => {
  const states = reduce({}, { type: "progress", progress: progress("settle", 10) });
  assert.equal(states.a.progress.stage, "settle");
  assert.deepEqual(reduce(states, { type: "reset" }), {});
});

test("busy keeps it running, other failures end it, cancelling says nothing", () => {
  const running = reduce({}, { type: "started", image: "a" });
  assert.deepEqual(reduce(running, failed("busy")), running);
  assert.deepEqual(reduce(running, failed("resource")), {});
  assert.deepEqual(reduce(running, failed("cancelled")), {});
  assert.equal(failureText({ kind: "cancelled", message: "m" }), null);
  assert.equal(failureText({ kind: "resource", message: "m" }), "m");
});

test("an older service hides everything", () => {
  assert.equal(preparedView(false, true, { progress: null }), "hidden");
  assert.equal(preparedView(true, false, undefined), "offer");
  assert.equal(preparedView(true, true, { progress: null }), "running");
  assert.equal(preparedView(true, true, undefined), "ready");
  assert.equal(preparedChoice(false, true, 0), "hidden");
  assert.equal(preparedChoice(true, false, 0), "hidden");
});

test("only turning the prepared disk off is sent", () => {
  assert.equal(preparedChoice(true, true, 0), "offered");
  assert.equal(preparedChoice(true, true, 1), "not_with_layers");
  assert.equal(preparedParam("offered", true), undefined);
  assert.equal(preparedParam("offered", false), false);
  assert.equal(preparedParam("not_with_layers", false), undefined);
  assert.equal(preparedParam("hidden", false), undefined);
});

test("stages are told in plain words", () => {
  assert.deepEqual(progressView(null), { text: "Preparing…", percent: null });
  assert.deepEqual(progressView(progress("boot", 45)), { text: "Starting Android · 45%", percent: 45 });
  assert.deepEqual(progressView(progress("stop", 0)), { text: "Shutting down", percent: null });
  assert.deepEqual(progressView(progress("keep", 100)), { text: "Keeping the disk · 100%", percent: 100 });
});
