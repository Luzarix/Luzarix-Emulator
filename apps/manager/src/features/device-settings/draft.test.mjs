// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { changeForm, changeText, isChanged, member, onlyProxyChanged, openDraft, withCountry, withMember, withNetworkMode, withProxy, withProxyId, withRecovery, withVersion } from "./draft.ts";
import { lineOfMember, refusedMember } from "./errors.ts";
import { fileName, portable, proxyWithoutUser } from "./portable.ts";

const base = { luz_config: "1.1", profile: "testing", image: { id: "a" }, memory: { size_mib: 4096 } };

test("an absent member stays absent and a default is never written", () => {
  const draft = openDraft(base);
  assert.equal(member(draft.config, "cpu.count"), undefined);
  const set = changeForm(draft, (config) => withMember(config, "cpu.count", 6));
  assert.deepEqual(set.config.cpu, { count: 6 });
  const cleared = changeForm(set, (config) => withMember(config, "cpu.count", undefined));
  assert.equal("cpu" in cleared.config, false);
  assert.equal(isChanged(cleared, base), false);
});

test("a group keeps its other members", () => {
  const config = withMember({ cpu: { count: 2, hidden_features: ["sha"] } }, "cpu.count", undefined);
  assert.deepEqual(config, { cpu: { hidden_features: ["sha"] } });
});

test("the form and the text are one draft and round trip", () => {
  let draft = changeForm(openDraft(base), (config) => withMember(config, "power_mode", "eco"));
  assert.deepEqual(JSON.parse(draft.text), draft.config);
  draft = changeText(draft, draft.text.replace('"eco"', '"balanced"'));
  assert.equal(member(draft.config, "power_mode"), "balanced");
  draft = changeForm(draft, (config) => withMember(config, "cpu.count", 2));
  assert.match(draft.text, /"balanced"/);
});

test("broken text keeps the last configuration and stops the form", () => {
  const draft = changeText(openDraft(base), '{\n  "profile": "testing",\n}');
  assert.equal(draft.error.line, 3);
  assert.equal(draft.config, base);
  assert.equal(changeForm(draft, (config) => withMember(config, "cpu.count", 2)), draft);
  assert.equal(isChanged(draft, base), true);
  assert.notEqual(changeText(openDraft(base), "[1]").error, null);
});

test("key order is not a change", () => {
  const text = JSON.stringify({ memory: { size_mib: 4096 }, image: { id: "a" }, profile: "testing", luz_config: "1.1" });
  assert.equal(isChanged(changeText(openDraft(base), text), base), false);
});

test("the version is raised for newer members and never lowered", () => {
  const draft = openDraft({ ...base, luz_config: "1.0" });
  assert.equal(changeForm(draft, (c) => withMember(c, "wallpaper", "flow")).config.luz_config, "1.1");
  assert.equal(changeForm(draft, (c) => withMember(c, "gpu.mode", "auto")).config.luz_config, "1.3");
  assert.equal(changeForm(draft, (c) => withMember(c, "time_zone", "Asia/Tokyo")).config.luz_config, "1.4");
  assert.equal(changeForm(draft, (c) => withMember(c, "cpu.count", 2)).config.luz_config, "1.0");
});

test("the proxy follows the kind of network", () => {
  const wifi = withProxy(base, " socks5://h:1080 ");
  assert.deepEqual(wifi.network, { mode: "wifi", proxy: "socks5://h:1080" });
  const mobile = withNetworkMode(wifi, "mobile", "DE");
  assert.deepEqual(mobile.network, { mode: "mobile", country: "DE", proxy: "socks5://h:1080" });
  assert.deepEqual(withCountry(withMember(mobile, "network.operator", "26201"), "FR").network, {
    mode: "mobile",
    country: "FR",
    proxy: "socks5://h:1080",
  });
  assert.deepEqual(withNetworkMode(mobile, "none", "DE").network, { mode: "none" });
  assert.equal("network" in withNetworkMode(mobile, undefined, "DE"), false);
  assert.equal("network" in withProxy(wifi, ""), false);
});

test("a proxy of the list takes the place of an own address and follows the network", () => {
  const own = withProxy(base, "socks5://h:1080");
  const listed = changeForm(openDraft(own), (config) => withProxyId(config, "id-1")).config;
  assert.deepEqual(listed.network, { mode: "wifi", proxy_id: "id-1" });
  assert.equal(listed.luz_config, "1.4");
  assert.deepEqual(withProxy(listed, "http://h:80").network, { mode: "wifi", proxy: "http://h:80" });
  const mobile = withNetworkMode(listed, "mobile", "DE");
  assert.deepEqual(mobile.network, { mode: "mobile", country: "DE", proxy_id: "id-1" });
  assert.deepEqual(withProxyId(mobile, undefined).network, { mode: "mobile", country: "DE" });
  assert.deepEqual(withNetworkMode(mobile, "none", "DE").network, { mode: "none" });
  assert.equal("network" in withProxyId(listed, undefined), false);
});

test("a change of the proxy alone is known from every other one", () => {
  const change = (config, next) => onlyProxyChanged(changeForm(openDraft(config), next), config);
  assert.equal(change(base, (config) => withProxyId(config, "id-1")), true);
  assert.equal(change({ ...base, network: { mode: "wifi", proxy: "http://h:80" } }, (config) => withProxyId(config, undefined)), true);
  assert.equal(change({ ...base, network: { mode: "mobile", country: "DE" } }, (config) => withProxyId(config, "id-1")), true);
  assert.equal(change(base, (config) => withMember(withProxyId(config, "id-1"), "cpu.count", 2)), false);
  assert.equal(change(base, (config) => withNetworkMode(config, "mobile", "DE")), false);
  assert.equal(change(base, (config) => config), false);
  assert.equal(onlyProxyChanged(changeText(openDraft(base), "{"), base), false);
});

test("a saved file has no proxy user, password or phone number", () => {
  const config = { ...base, network: { mode: "mobile", country: "DE", number: "+4912345", proxy: "socks5://me:p@ss@host:1080" } };
  const out = portable(config);
  assert.deepEqual(JSON.parse(out.text).network, { mode: "mobile", country: "DE", proxy: "socks5://host:1080" });
  assert.equal(out.omitted.length, 2);
  assert.doesNotMatch(out.text, /p@ss|4912345/);
  assert.deepEqual(portable(base).omitted, []);
  const listed = portable({ ...base, network: { mode: "wifi", proxy_id: "id-1" } });
  assert.deepEqual(JSON.parse(listed.text).network, { mode: "wifi" });
  assert.match(listed.omitted.join(), /list of this computer/);
  assert.equal(fileName('a/b:"c"'), "a_b__c_.luz.json");
});

test("the refused member is found in the text", () => {
  const text = openDraft({ ...base, cpu: { count: 2 }, display: { width: 1 } }).text;
  assert.equal(refusedMember(text, "config.image").member, "image");
  assert.equal(refusedMember(text, "config.cpu.count").line, lineOfMember(text, "cpu.count"));
  assert.equal(refusedMember(text, "unknown field `width`, expected one of `x`").line, lineOfMember(text, "display.width"));
  assert.deepEqual(refusedMember(text, "3 devices"), { member: null, line: null });
});

test("no part of a proxy's user or password stays, whatever it holds", () => {
  for (const url of ["socks5://user:pa/ss@10.0.0.1:1080", "socks5://user:p@ss@10.0.0.1:1080", "SOCKS5://u:p w@10.0.0.1:1080"]) {
    assert.match(proxyWithoutUser(url), /^socks5:\/\/10\.0\.0\.1:1080$/i);
  }
  assert.equal(proxyWithoutUser("user:pass@10.0.0.1:1080"), "10.0.0.1:1080");
  assert.equal(proxyWithoutUser("http://10.0.0.1:8080"), "http://10.0.0.1:8080");
});

test("recovery writes only what differs from its default", () => {
  const base = { luz_config: "1.1" };
  assert.deepEqual(withVersion(withRecovery(base, "after_failure", true)), base);
  assert.deepEqual(withVersion(withRecovery(base, "when_frozen", true)), { luz_config: "1.4", recovery: { when_frozen: true } });
  assert.deepEqual(withRecovery({ recovery: { after_failure: false } }, "after_failure", true), {});
});
