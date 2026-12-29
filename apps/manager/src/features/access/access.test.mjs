// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";

import { TOKEN_NAME, addressLine, addressOf, choiceFor, connected, isOn, LEVELS, parseLines, reachOf, rightsLine, tokenRequest, tokenUse } from "./access.ts";

const own = [{ address: "192.168.1.20", connection: "Ethernet" }, { address: "10.8.0.3" }];
const network = { tls: false, origins: [], hosts: ["pc.example"], computer_addresses: own };

test("the choice listens with TLS and sends the computer's names again", () => {
  assert.deepEqual(choiceFor("computer", undefined, network, "", ""), { listen: "127.0.0.1:7440", tls: true, origins: [], hosts: ["pc.example"] });
  assert.equal(choiceFor("network", addressOf(network), network, "", "").listen, "192.168.1.20:7440");
  assert.equal(choiceFor("network", undefined, network, "", ""), null);
  assert.deepEqual(choiceFor("computer", undefined, network, "", " media.example\n\n192.0.2.40 ").stream_hosts, ["media.example", "192.0.2.40"]);
});

test("the address: where it listens now, else the first of the list", () => {
  assert.equal(addressOf(network), "192.168.1.20");
  assert.equal(addressOf({ ...network, listening: "10.8.0.3:7440" }), "10.8.0.3");
  assert.equal(addressOf({ ...network, listening: "127.0.0.1:7440" }), "192.168.1.20");
  assert.equal(addressOf({ ...network, computer_addresses: undefined }), undefined);
  assert.deepEqual(own.map(addressLine), ["192.168.1.20 · Ethernet", "10.8.0.3"]);
});

test("web pages: one per line, without empty lines, doubles and trailing slashes", () => {
  assert.deepEqual(parseLines(" https://a.example/ \n\nhttps://a.example\r\nhttp://b.example:8080"), [
    "https://a.example",
    "http://b.example:8080",
  ]);
});

test("on means listening or saying why not", () => {
  assert.equal(isOn(network), false);
  assert.equal(isOn({ ...network, listening: "127.0.0.1:7440" }), true);
  assert.equal(isOn({ ...network, problem: "the port is in use" }), true);
  assert.equal(reachOf({ ...network, listening: "127.0.0.1:7440" }), "computer");
  assert.equal(reachOf({ ...network, listening: "192.168.1.20:7440" }), "network");
});

test("tokens: connected now, last used, never used", () => {
  const token = { name: "a", created_at_ms: 0, connections: 0 };
  assert.equal(tokenUse(token, 1000), "Never used");
  assert.equal(tokenUse({ ...token, last_used_at_ms: 0 }, 5 * 60_000), "Used 5 min ago");
  assert.equal(tokenUse({ ...token, connections: 2 }, 0), "Connected now (2)");
  assert.equal(connected([token, { ...token, connections: 2 }]), 2);
  assert.ok(TOKEN_NAME.test("my-laptop.1") && !TOKEN_NAME.test("-x") && !TOKEN_NAME.test("a b"));
});

test("a token: control first, devices only below manage and only when chosen", () => {
  assert.equal(LEVELS[0].value, "control");
  assert.deepEqual(tokenRequest("a", "control", []), { name: "a", rights: "control" });
  assert.deepEqual(tokenRequest("a", "view", ["d1"]), { name: "a", rights: "view", devices: ["d1"] });
  assert.deepEqual(tokenRequest("a", "manage", ["d1"]), { name: "a", rights: "manage" });
});

test("the list shows level and devices", () => {
  const token = { name: "a", created_at_ms: 0, connections: 0 };
  const names = new Map([["d1", "Phone"]]);
  assert.equal(rightsLine({ ...token, rights: "manage" }, names), "Manage · every device");
  assert.equal(rightsLine({ ...token, rights: "view", devices: ["d1", "d2"] }, names), "View · only Phone, a deleted device");
  assert.equal(rightsLine(token, names), "Lets nobody in: made by a newer version");
});
