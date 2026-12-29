// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { boundKeys, keyLabel, parseMap, problemOf } from "./keymap.ts";
import { Machine } from "./machine.ts";

const BUTTONS = ["BTN_A", "BTN_TL"];
const tap = { type: "tap", key: "Space", at: [0.5, 0.5] };
const stick = { type: "stick", up: "KeyW", down: "KeyS", left: "KeyA", right: "KeyD", at: [0.2, 0.8], radius: 0.1 };
const look = { type: "look", key: "KeyQ", at: [0.7, 0.5], speed: 1 };
const swipe = { type: "swipe", key: "KeyE", from: [0.5, 0.8], to: [0.5, 0.2], ms: 100 };
const button = { type: "button", key: "KeyF", button: "BTN_A" };
const map = { format: "luz_keymap/1", package: "a.b", name: "Game", items: [tap, stick, look, swipe, button] };
const acts = (out) => out.touches.map((t) => `${t.pointer}:${t.action}`);

test("a map is checked before it is used", () => {
  assert.equal(problemOf(map, BUTTONS), null);
  assert.match(problemOf({ ...map, format: "x" }, BUTTONS), /format/);
  assert.match(problemOf({ ...map, items: [tap, { ...tap }] }, BUTTONS), /twice/);
  assert.match(problemOf({ ...map, items: [{ ...tap, at: [2, 0] }] }, BUTTONS), /point/);
  assert.match(problemOf({ ...map, items: [{ ...tap, key: "" }] }, BUTTONS), /no key/);
  assert.match(problemOf({ ...map, items: [{ ...tap, key: "Escape" }] }, BUTTONS), /Back/);
  assert.match(problemOf({ ...map, items: [{ ...button, button: "BTN_Z" }] }, BUTTONS), /button/);
  assert.equal(parseMap(JSON.stringify(map), "c.d", BUTTONS).package, "c.d");
  assert.throws(() => parseMap("{", "c.d", BUTTONS), /JSON/);
  assert.deepEqual(boundKeys(map.items), ["Space", "KeyW", "KeyS", "KeyA", "KeyD", "KeyQ", "KeyE", "KeyF"]);
  assert.deepEqual(["KeyW", "Digit1", "MouseLeft"].map(keyLabel), ["W", "1", "LMB"]);
});

test("each item has a finger of its own", () => {
  const machine = new Machine(map.items, 0.5);
  assert.deepEqual(acts(machine.key("Space", true, 0)), ["1:down"]);
  assert.deepEqual(acts(machine.key("KeyW", true, 0)), ["2:down", "2:move"]);
  assert.deepEqual(acts(machine.key("Space", true, 1)), [], "a repeated press");
  assert.deepEqual(acts(machine.key("Space", false, 2)), ["1:up"]);
  assert.deepEqual(acts(machine.key("KeyW", false, 3)), ["2:up"]);
});

test("a stick's circle is round on a tall picture", () => {
  const machine = new Machine([stick], 0.5);
  const up = machine.key("KeyW", true, 0).touches.at(-1);
  assert.ok(Math.abs(up.y - (0.8 - 0.05)) < 1e-9 && up.x === 0.2);
  const right = machine.key("KeyD", true, 0).touches.at(-1);
  assert.ok(right.x > 0.2 && right.y < 0.8);
});

test("look captures the mouse and sets the finger down again before the edge", () => {
  const machine = new Machine(map.items, 0.5);
  const on = machine.key("KeyQ", true, 0);
  assert.equal(on.lock, true);
  machine.key("KeyQ", false, 0);
  assert.deepEqual(acts(machine.mouse(0.1, 0)), ["1:move"]);
  assert.deepEqual(acts(machine.mouse(0.5, 0)), ["1:up", "1:down", "1:move"]);
  assert.equal(machine.key("KeyQ", true, 1).lock, false);
  assert.deepEqual(acts(machine.mouse(0.1, 0)), []);
});

test("a swipe runs for its time and release lifts everything", () => {
  const machine = new Machine(map.items, 0.5);
  assert.deepEqual(acts(machine.key("KeyE", true, 0)), ["1:down"]);
  assert.ok(machine.busy);
  assert.deepEqual(acts(machine.tick(50)), ["1:move"]);
  assert.deepEqual(acts(machine.tick(120)), ["1:move", "1:up"]);
  assert.ok(!machine.busy);
  machine.key("KeyF", true, 0);
  assert.deepEqual(machine.buttons(), ["BTN_A"]);
  machine.key("KeyQ", true, 0);
  const out = machine.releaseAll();
  assert.equal(out.lock, false);
  assert.deepEqual(acts(out), ["1:up"]);
  assert.deepEqual(machine.buttons(), []);
});
