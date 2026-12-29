// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { member, openDraft, changeForm, withApp, withRoot } from "./draft.ts";
import { canSwitchRoot, optionalApps, cpuChoices, defaultsOf } from "./usage.ts";

const profiles = [
  { id: "minimal", cpu_limit: 2, defaults: { cpu: { count: 2 }, memory: { size_mib: 2048 }, display: { width: 720 }, power_mode: "eco" } },
];

test("a profile's numbers come from the service only", () => {
  const minimal = defaultsOf(profiles, "minimal");
  assert.equal(minimal.cpus, 2);
  assert.equal(minimal.power_mode, "eco");
  assert.equal(minimal.height, undefined);
  assert.equal(defaultsOf(profiles, "testing"), null);
  assert.equal(defaultsOf([], "minimal"), null);
});

test("processor counts above the profile's limit are not offered", () => {
  assert.deepEqual(cpuChoices([2, 4, 6], 2), [2]);
  assert.deepEqual(cpuChoices([2, 4, 6], 8), [2, 4, 6]);
  assert.deepEqual(cpuChoices([2, 4, 6], undefined), [2, 4, 6]);
});

test("the image says which extra apps a device can have", () => {
  assert.deepEqual(optionalApps({ features: ["agent", "app_clock", "app_notes"] }), ["clock", "notes"]);
  assert.deepEqual(optionalApps(undefined), []);
  const picked = changeForm(openDraft({ luz_config: "1.1" }), (config) => withApp(withApp(config, "clock", true), "notes", true));
  assert.deepEqual([picked.config.apps, picked.config.luz_config], [["clock", "notes"], "1.4"]);
  const none = changeForm(picked, (config) => withApp(withApp(config, "clock", false), "notes", false));
  assert.equal(member(none.config, "apps"), undefined);
});

test("root is written only when off and needs the image's feature", () => {
  const draft = openDraft({ luz_config: "1.1" });
  const off = changeForm(draft, (config) => withRoot(config, false));
  assert.equal(off.config.root, false);
  assert.equal(off.config.luz_config, "1.4");
  const on = changeForm(off, (config) => withRoot(config, true));
  assert.equal(member(on.config, "root"), undefined);
  assert.equal(canSwitchRoot({ features: ["layers", "root_switch"] }), true);
  assert.equal(canSwitchRoot({}), false);
  assert.equal(canSwitchRoot(undefined), false);
});
