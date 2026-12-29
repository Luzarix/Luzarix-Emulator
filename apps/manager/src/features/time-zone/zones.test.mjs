// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { automaticLine, chosenLine, throughOf } from "./automatic.ts";
import { offsetOf, steps, zoneName } from "./zones.ts";

const WINTER = new Date("2026-12-28T12:00:00Z");

function all() {
  const work = steps(WINTER);
  let step = work.next();
  while (!step.done) step = work.next();
  return step.value;
}

test("the list has every time zone with its offset, its country and the name of today", () => {
  const zones = all();
  const find = (id) => zones.find((zone) => zone.id === id);
  assert.ok(zones.length > 380);
  assert.deepEqual([find("Europe/Helsinki").offset, find("Europe/Helsinki").country], ["UTC+02:00", "Finland"]);
  assert.equal(new Set(zones.map((zone) => zone.name)).size, zones.length, "no name stands there twice");
  const kyiv = zones.find((zone) => zone.name === "Europe/Kyiv");
  for (const typed of ["kiev", "ukraine", "utc+2", "gmt+2", "+02:00"]) assert.ok(kyiv.text.includes(typed), typed);
  assert.ok(zones.find((zone) => zone.name === "Asia/Kolkata").text.includes("utc+5:30"));
});

test("a name is said as people write it, an unknown one has no offset", () => {
  assert.equal(zoneName("America/New_York"), "America/New York");
  assert.equal(offsetOf("Europe/Atlantis", WINTER), "");
  assert.equal(offsetOf("Etc/UTC", WINTER), "UTC");
});

const working = { ok: true, checked_at_ms: 1, udp: true, time_zone: "Europe/Helsinki" };

test("automatic follows the way to the internet and says when nobody knows it", () => {
  const proxies = { good: working, silent: { ...working, time_zone: undefined }, down: { ...working, ok: false }, fresh: undefined };
  const find = (id) => id in proxies && { last_check: proxies[id] };
  const line = (network) => automaticLine(throughOf(network, find, new Set(["busy"])), "Europe/Berlin");
  const wifi = (proxy_id) => ({ mode: "wifi", proxy_id });
  for (const direct of [undefined, { mode: "wifi" }, { mode: "none" }]) assert.equal(line(direct), "Europe/Berlin, as this computer");
  assert.equal(line(wifi("good")), "Europe/Helsinki, after the proxy");
  assert.equal(line({ mode: "mobile", country: "DE", proxy_id: "good" }), "Told by the mobile network (DE)");
  for (const unknown of [wifi("down"), wifi("fresh"), wifi("gone")]) assert.match(line(unknown), /^Not known, check the proxy first/);
  assert.match(line(wifi("silent")), /could not learn it/);
  assert.match(line(wifi("busy")), /is being checked$/);
  assert.match(line({ mode: "wifi", proxy: "http://192.0.2.1:80" }), /^Not known for a proxy outside the list/);
});

test("a chosen one is warned of when the proxy comes out where it is another time", () => {
  const said = (zone, through) => chosenLine(zone, through, WINTER);
  assert.deepEqual(said("Asia/Tokyo", { by: "computer" }), { line: "UTC+09:00, whatever the device connects through", warn: false });
  assert.equal(said("Asia/Tokyo", { by: "proxy", check: working }).warn, true);
  assert.equal(said("Europe/Kiev", { by: "proxy", check: working }).warn, false, "the same time");
  assert.equal(said("Europe/Atlantis", { by: "computer" }).warn, true);
});
