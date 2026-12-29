// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { fromStandard, GamepadSender, REST, withButtons } from "./gamepad.ts";

const pad = (pressed = {}, axes = [0, 0, 0, 0]) => ({
  buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: i in pressed, value: pressed[i] ?? 0 })),
  axes,
});

test("the standard mapping names buttons, triggers and the directional pad", () => {
  const state = fromStandard(pad({ 0: 1, 2: 1, 7: 0.5, 14: 1, 13: 1, 16: 1 }));
  assert.deepEqual(state.buttons, ["BTN_A", "BTN_X", "BTN_MODE"]);
  assert.deepEqual(state.axes, { ABS_GAS: 0.5, ABS_HAT0X: -1, ABS_HAT0Y: 1 });
});

test("a stick near its middle is at rest", () => {
  assert.deepEqual(fromStandard(pad({}, [0.05, -0.05, 0.9, 0.01])).axes, { ABS_Z: 0.9, ABS_RZ: 0.01 });
});

test("a held state is repeated once a second and the release is sent once", () => {
  const sender = new GamepadSender();
  assert.equal(sender.next(REST, 0), null, "rest is what the device has");
  const held = withButtons(REST, ["BTN_A"]);
  assert.equal(sender.next(held, 1), held);
  assert.equal(sender.next(held, 500), null);
  assert.equal(sender.next(held, 1001), held);
  assert.equal(sender.next(REST, 1002), null, "not more than 120 a second");
  assert.equal(sender.next(REST, 1010), REST);
  assert.equal(sender.next(REST, 3000), null);
});
