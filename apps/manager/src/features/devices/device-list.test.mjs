// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { canTake, resultText } from "./bulk.ts";
import { groupOf, groupsOf, matches, NOTHING, onlyShown, ranged, searchText, toggled } from "./device-list.ts";

const device = (name, state, more = {}) => ({
  name, image: "android-17", image_found: true, network: { mode: "wifi" }, creator: "luzarix-manager", suspended: false, ...more, status: { state, cause: null, error: null, ...more.status },
});
const all = [
  device("Phone 1", "running"),
  device("Phone 2", "booting"),
  device("Phone 3", "stopping"),
  device("Phone 4", "stopped"),
  device("Phone 5", "stopped", { suspended: true }),
  device("Phone 6", "stopped", { status: { cause: "vm_failed" } }),
];

test("each device is in one state, and only states with a device can be chosen", () => {
  assert.deepEqual(all.map(groupOf), ["running", "starting", "all", "stopped", "asleep", "failed"]);
  assert.deepEqual(groupsOf(all, all, "all").map(({ label, count }) => `${label} ${count}`), ["All 6", "Running 1", "Starting 1", "Asleep 1", "Stopped 1", "Failed 1"]);
  // The chosen state stays although its last device left it.
  assert.deepEqual(groupsOf(all.slice(0, 1), all.slice(0, 1), "asleep").map(({ value }) => value), ["all", "running", "asleep"]);
  // A search changes the numbers, not the states.
  assert.deepEqual(groupsOf(all.slice(0, 2), [], "all").map(({ value, count }) => `${value} ${count}`), ["all 0", "running 0", "starting 0"]);
});

test("the search finds name, Android, network and state", () => {
  const text = searchText(device("Checkout tests", "stopped", { suspended: true, network: { mode: "mobile", country: "DE", operator: "26201", generation: "5g" } }), "Android 17");
  for (const search of ["", "check", "android 17", "de 5g", "ASLEEP"]) assert.equal(matches(text, search), true, search);
  assert.equal(matches(text, "stopped"), false);
});

test("several are chosen one by one or as a range", () => {
  const shown = ["a", "b", "c", "d"];
  const ids = (selection) => [...selection.chosen].sort().join("");
  const one = toggled(NOTHING, "b");
  assert.equal(ids(one), "b");
  assert.equal(ids(ranged(one, shown, "d")), "bcd");
  assert.equal(ids(ranged(one, shown, "a")), "ab");
  assert.equal(ids(ranged(NOTHING, shown, "c")), "c");
  assert.equal(ids(toggled(one, "b")), "");
  // The one a range began with is not on the page any more.
  assert.equal(ids(ranged(one, ["c", "d"], "d")), "bd");
});

test("what is not on the page is not chosen", () => {
  const both = toggled(toggled(NOTHING, "a"), "b");
  assert.deepEqual([...onlyShown(both, ["b", "c"]).chosen], ["b"]);
  assert.equal(onlyShown(both, ["a", "b", "c"]), both);
});

test("an action is for the devices that can take it", () => {
  const takers = (action) => all.filter((item) => canTake(action, item, false)).map((item) => item.name.slice(-1)).join("");
  assert.deepEqual(["start", "sleep", "stop", "delete"].map(takers), ["456", "1", "12", "456"]);
  assert.equal(canTake("start", { ...all[3], image_found: false }, false), false);
  assert.equal(canTake("delete", all[3], true), false);
});

test("what came of an action is said with every refusal", () => {
  const refused = (count) => Array.from({ length: count }, (_, index) => ({ name: `Phone ${index + 1}`, why: "No such proxy" }));
  assert.equal(resultText("start", { done: 5, refused: [], left: 0 }), "5 started");
  assert.equal(resultText("start", { done: 5, refused: refused(1), left: 0 }), "5 started, 1 refused\nPhone 1: No such proxy");
  assert.equal(resultText("sleep", { done: 0, refused: refused(2), left: 1 }), "None went to sleep, 2 refused, 1 not begun\nPhone 1: No such proxy\nPhone 2: No such proxy");
  assert.equal(resultText("stop", { done: 1, refused: refused(6), left: 0 }).split("\n").at(-1), "and 3 more");
});
