// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { changeOf, fieldsOf, losesPassword, problemOf, urlOf } from "./address.ts";
import { CheckQueue } from "./check-queue.ts";
import { AUTOMATIC, CHECK_SERVICES, isOwnService, keepService, keptService, serviceName, serviceUrl } from "./check-service.ts";
import { homeLikeLine, isHomeLike, longReasons, shortReasons, telltales } from "./home-like.ts";
import { importedText, needsKind, outcomes, proxyLines, refusedLines, urlOfLine } from "./lines.ts";
import { countGroups, countProxies, inGroup, keepSame, matches, ordered, searchText, usersOf } from "./proxy-list.ts";
import { ago, cardWord, carriesUdp, choiceLine, namesOf, rotatedText, stateOf, titleOf, withoutDetail } from "./proxy-view.ts";
import { proxyRefusal } from "./refusal.ts";

const proxy = (id, more = {}) => ({ id, kind: "socks5", host: "192.0.2.1", port: 1080, has_password: false, can_rotate: false, devices: [], ...more });
const works = (more = {}) => ({ ok: true, checked_at_ms: 0, latency_ms: 184, exit_ip: "203.0.113.7", country: "DE", udp: true, ...more });
const german = proxy("a", { name: "Berlin", last_check: works() });
const broken = proxy("b", { host: "proxy.example", last_check: { ok: false, checked_at_ms: 0, udp: false, error: "wrong user or password" } });
const fresh = proxy("c", { name: "Another", kind: "http", port: 8080 });
const sealed = proxy("d", { name: "Moved", last_check: works({ country: "AT", latency_ms: 40 }), problem: "sealed by another user" });

test("a proxy is one of four, whatever its last check said", () => {
  assert.deepEqual([german, broken, fresh, sealed].map(stateOf), ["working", "failed", "unchecked", "problem"]);
  assert.deepEqual(countProxies([german, broken, fresh, sealed]), { problem: 1, failed: 1, working: 1, unchecked: 1, all: 4 });
  assert.equal(titleOf(broken), "proxy.example:1080");
});

test("UDP is known only where it can be", () => {
  assert.deepEqual([german, broken, fresh].map(carriesUdp), [true, undefined, false]);
  assert.equal(carriesUdp(proxy("x", { last_check: works({ udp: false }) })), false);
});

test("a line to choose by says country, latency and what is missing", () => {
  assert.equal(choiceLine(german), "Germany · 184 ms");
  assert.equal(choiceLine(proxy("x", { kind: "http", last_check: works({ country: undefined }) })), "Country unknown · 184 ms · TCP only");
  assert.equal(choiceLine(broken), "Did not work: wrong user or password");
  assert.equal(choiceLine(fresh), "Not checked yet");
});

test("devices are named, the many as a number", () => {
  const names = (count) => namesOf(Array.from({ length: count }, (_, index) => ({ name: `P${index + 1}` })));
  assert.deepEqual([0, 1, 2, 3, 5].map(names), ["", "P1", "P1 and P2", "P1, P2 and P3", "P1, P2 and 3 more"]);
});

test("times are said as people say them", () => {
  const now = Date.UTC(2026, 11, 24, 12);
  const past = (ms) => ago(now - ms, now);
  assert.deepEqual([0, 59_000, 60_000, 3_600_000, 90_000_000, 3 * 86_400_000].map(past), ["just now", "just now", "1 min ago", "1 h ago", "yesterday", "3 days ago"]);
  assert.match(past(60 * 86_400_000), /2026/);
  assert.equal(ago(now + 5000, now), "just now");
});

test("the card names the country and warns of what keeps the device offline", () => {
  const find = (id) => [german, broken, sealed].find((item) => item.id === id);
  const word = (network) => cardWord(network, find);
  assert.deepEqual(word({ mode: "wifi", proxy_id: "a" }), { word: "Germany", country: "DE", title: "Through Berlin · Germany · 184 ms", warn: false });
  const inCity = proxy("e", { last_check: works({ city: "Hamburg" }) });
  assert.deepEqual([cardWord({ mode: "wifi", proxy_id: "e" }, () => inCity).word, cardWord({ mode: "wifi", proxy_id: "c" }, () => fresh).word], ["Hamburg", "Proxy"]);
  assert.equal(word({ mode: "mobile", country: "DE", operator: "", generation: "4g", proxy_id: "b" }).word, "Proxy failed");
  assert.equal(word({ mode: "wifi", proxy_id: "d" }).warn, true);
  assert.equal(word({ mode: "wifi", proxy_id: "gone" }).word, "Proxy missing");
  assert.equal(word({ mode: "wifi", proxy: "http://192.0.2.9:80" }).title, "Through http://192.0.2.9:80");
  assert.equal(word({ mode: "wifi" }), null);
  assert.equal(word({ mode: "none" }), null);
  assert.deepEqual([cardWord({ mode: "wifi", proxy_id: "gone" }, null).warn, cardWord({ mode: "wifi" }, null)], [false, null]);
});

test("the search finds name, address, country, state and device", () => {
  const text = searchText(german, [{ name: "Checkout tests" }]);
  for (const search of ["", "berl", "192.0.2.1:1080", "203.0.113", "germany", "de", "socks5 GERMANY", "checkout", "working"]) assert.equal(matches(text, search), true, search);
  assert.equal(matches(text, "austria"), false);
  assert.equal(matches(text, "germany http"), false);
  assert.equal(matches(searchText(broken), "failed"), true);
});

test("each order puts first what is asked for", () => {
  const all = [german, broken, fresh, proxy("e", { name: "quick", last_check: works({ latency_ms: 20, country: "US" }) })];
  const ids = (order) => ordered(all, order).map((item) => item.id).join("");
  assert.equal(ids("added"), "abce");
  assert.equal(ids("name"), "cabe");
  assert.equal(ids("country"), "aebc");
  assert.equal(ids("speed"), "eabc");
  assert.equal(ids("failed"), "bcae");
});

test("a new list keeps the objects that did not change", () => {
  const next = keepSame([german, broken], [{ ...german }, { ...broken, name: "Other" }, fresh]);
  assert.equal(next[0], german);
  assert.equal(next[1].name, "Other");
  assert.equal(next[2], fresh);
});

test("devices are found by the proxy they name", () => {
  const devices = [{ name: "1", network: { mode: "wifi", proxy_id: "a" } }, { name: "2", network: { mode: "none" } }, { name: "3", network: { mode: "mobile", proxy_id: "a" } }];
  assert.deepEqual([...usersOf(devices)].map(([id, users]) => [id, users.map((user) => user.name)]), [["a", ["1", "3"]]]);
});

test("every line has its outcome, the refused ones first", () => {
  const text = "# mine\n192.0.2.1:1080\n\nnonsense\nhttp://192.0.2.2:80\n192.0.2.1:1080\n";
  const result = { added: [german, fresh], skipped: [{ line: 4, reason: "no port" }, { line: 6, reason: "in the list already", listed: "a" }] };
  assert.deepEqual(proxyLines(text).map((line) => line.line), [2, 4, 5, 6]);
  assert.deepEqual(outcomes(text, result).map(({ line, result }) => [line, result]), [[4, "refused"], [6, "listed"], [2, "added"], [5, "added"]]);
  assert.equal(refusedLines(text, result), "nonsense");
  assert.equal(importedText(result), "2 proxies added, 1 in the list already, 1 line not understood");
  assert.equal(importedText({ added: [], skipped: [{ line: 1, reason: "", listed: "a" }] }), "1 in the list already");
  assert.equal(importedText({ added: [german], skipped: [] }), "1 proxy added");
  assert.equal(needsKind(text), true);
  assert.equal(needsKind("# a:1\nsocks5://a:1"), false);
});

test("fields become an address whatever the password holds, and only what differs is sent", () => {
  const stored = proxy("a", { username: "me", has_password: true, can_rotate: true, name: "Berlin" });
  const fields = fieldsOf(stored);
  assert.equal(changeOf(stored, fields), null);
  assert.equal(urlOf({ ...fields, password: "p@ss:/ word" }), "socks5://me:p%40ss%3A%2F%20word@192.0.2.1:1080");
  assert.deepEqual(changeOf(stored, { ...fields, port: "1081" }), { proxy: "a", url: "socks5://me@192.0.2.1:1081" });
  assert.deepEqual(changeOf(stored, { ...fields, name: "" }), { proxy: "a", name: "" });
  assert.deepEqual(changeOf(stored, { ...fields, dropLink: true }), { proxy: "a", rotate_url: "" });
  assert.equal(losesPassword(stored, { ...fields, user: "you" }), true);
  assert.equal(losesPassword(stored, { ...fields, host: "192.0.2.9" }), true);
  assert.equal(losesPassword(stored, { ...fields, port: "1081" }), false);
  assert.equal(problemOf(fields), null);
  for (const wrong of [{ host: "" }, { host: "http://a" }, { port: "0" }, { port: "70000" }, { user: "", password: "x" }, { link: "provider.example/new" }]) assert.notEqual(problemOf({ ...fields, ...wrong }), null);
});

test("checks run a few at a time, are not doubled, and stop", async () => {
  const ends = new Map();
  const begun = [];
  let progress;
  const queue = new CheckQueue((id) => new Promise((end) => (begun.push(id), ends.set(id, end))), (now) => (progress = now), 2);
  const finish = async (id) => (ends.get(id)(), await new Promise((done) => setTimeout(done)));
  queue.add(["a", "b", "c", "a"]);
  queue.add(["b", "d"]);
  assert.deepEqual(begun, ["a", "b"]);
  assert.deepEqual([progress.done, progress.total, progress.checking.size], [0, 4, 4]);
  await finish("a");
  assert.deepEqual([begun.length, progress.done, progress.total], [3, 1, 4]);
  queue.stop();
  assert.deepEqual([[...progress.checking], progress.total], [["b", "c"], 0]);
  await finish("b");
  await finish("c");
  assert.deepEqual([begun.length, progress.checking.size, progress.total], [3, 0, 0]);
  queue.add(["d"]);
  await finish("d");
  assert.deepEqual([begun.length, progress.checking.size, progress.done, progress.total], [4, 0, 0, 0]);
});

test("a new exit address is told, and the same one too", () => {
  assert.equal(rotatedText(works(), works({ exit_ip: "203.0.113.8" })), "The exit address is now 203.0.113.8 (Germany)");
  assert.match(rotatedText(works(), works()), /same exit address/);
  assert.match(rotatedText(undefined, { ok: false, udp: false, checked_at_ms: 0, error: "no answer" }), /does not work now: no answer/);
});

test("a start refused because of the proxy is said in plain words", () => {
  const detail = "config.network.proxy_id";
  assert.match(proxyRefusal({ kind: "not_found", detail, message: "" }), /not in the list any more/);
  assert.equal(proxyRefusal({ kind: "invalid_params", detail, message: "The proxy cannot be used: enter its password again" }),
    "Not started, because its proxy cannot be used: enter its password again.");
  assert.equal(proxyRefusal({ kind: "runtime", detail }), "Not started, because its proxy cannot be used.");
  assert.equal(proxyRefusal({ kind: "runtime", detail: null, message: "" }), null);
  assert.equal(proxyRefusal("text"), null);
});

test("a failure loses only what stands in brackets at its end", () => {
  assert.equal(withoutDetail("Nothing accepts connections at h:1 (connection refused)"), "Nothing accepts connections at h:1");
  assert.equal(withoutDetail("The proxy (h:1) wants a password"), "The proxy (h:1) wants a password");
});

test("a line is read for a check as the service reads it for the list", () => {
  const lines = [
    ["  gate.example:1080 ", "socks5://gate.example:1080"],
    ["192.0.2.1:8080:user:p:a%s@s", "socks5://user:p%3Aa%25s%40s@192.0.2.1:8080"],
    ["us er:p@ss/w0rd#1@192.0.2.2:3128", "socks5://us%20er:p%40ss%2Fw0rd%231@192.0.2.2:3128"],
    ["HTTP://user:p%40ss@192.0.2.3:80/", "http://user:p%40ss@192.0.2.3:80"],
    ["http://user:100%@192.0.2.4:80", "http://user:100%25@192.0.2.4:80"],
    ["socks4://192.0.2.5:9:me:pw", "socks4://me:pw@192.0.2.5:9"],
    ["user:1234:x@localhost:90", "socks5://user:1234%3Ax@localhost:90"],
  ];
  for (const [line, url] of lines) assert.equal(urlOfLine(line, "socks5"), url);
  for (const line of ["", "secret", "192.0.2.1:80:secret", "user:secret:192.0.2.1:80", "user:secret@192.0.2.1", "[2001:db8::1]:80"]) assert.equal(urlOfLine(line, "http"), null, line);
});

const android = { system: "linux" };

test("a proxy is home-like when it works, carries UDP, stays and leaves as a device does", () => {
  assert.equal(isHomeLike(works(android)), true);
  assert.equal(isHomeLike(works({ ...android, exit_lasts_s: 6 * 3600 })), true);
  // What opens the connections is not known: nothing speaks against it, and it is not said to be home-like.
  assert.deepEqual([isHomeLike(works()), telltales(works())], [false, []]);
  assert.equal(isHomeLike(undefined), false);
  // It is like one: whose network the address is in stays open, also where the name of the network is known.
  assert.match(homeLikeLine(works({ ...android, network: "AS64500 Example" })), /^Like a home connection .*Whose network it is, the line above tells\.$/);
  assert.match(homeLikeLine(works(android)), /the check could not learn\.$/);
  assert.deepEqual(telltales({ ...works({ system: "windows" }), ok: false }), []);
  assert.deepEqual(telltales(works({ system: "windows", udp: false, exit_lasts_s: 0 })), ["system", "udp", "moves"]);
});

test("what speaks against a proxy is said in words", () => {
  const check = works({ system: "apple", udp: false, exit_lasts_s: 600 });
  assert.deepEqual(shortReasons(check), ["macOS or iOS", "no UDP", "changes address"]);
  const [system, udp, moves] = longReasons(check);
  assert.match(system, /macOS or iOS/);
  assert.match(udp, /no UDP/);
  assert.match(moves, /seen after 10 min/);
  assert.match(longReasons(works({ exit_lasts_s: 0 }))[0], /^Every connection/);
  assert.match(longReasons(works({ exit_lasts_s: 7300 }))[0], /after 2 h/);
});

test("the list is narrowed to the working, the home-like and those that do not work", () => {
  const home = proxy("h", { last_check: works({ ...android, city: "Helsinki", network: "AS64500 Example Networks", country: "FI" }) });
  const all = [german, broken, fresh, sealed, home];
  assert.deepEqual(countGroups(all), { all: 5, working: 2, home: 1, failed: 2 });
  assert.deepEqual(["working", "home", "failed"].map((group) => all.filter((item) => inGroup(item, group)).map((item) => item.id).join("")), ["ah", "h", "bd"]);
  for (const search of ["helsinki", "as64500", "android finland"]) assert.equal(matches(searchText(home), search), true, search);
  assert.equal(choiceLine(home), "Helsinki, Finland · 184 ms · home-like");
  assert.equal(choiceLine(proxy("s", { last_check: works({ country: "SG", city: "Singapore" }) })), "Singapore · 184 ms");
});

test("the service of the checks is one of the known, or an https address of one's own", () => {
  assert.equal(serviceUrl(" ip.example.com/me "), "https://ip.example.com/me");
  for (const text of ["", "http://ip.example.com/", "localhost", "https://me@ip.example.com/", "a b.example", "https://"]) assert.equal(serviceUrl(text), null, text);
  assert.deepEqual([AUTOMATIC, CHECK_SERVICES[1].url, "https://ip.example.com/"].map(serviceName), ["Automatic", "Amazon AWS", "ip.example.com"]);
  assert.deepEqual([AUTOMATIC, CHECK_SERVICES[0].url, "https://ip.example.com/"].map(isOwnService), [false, false, true]);
  const kept = new Map();
  const storage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, value) };
  assert.equal(keptService(storage), AUTOMATIC);
  keepService(storage, "https://ip.example.com/");
  assert.equal(keptService(storage), "https://ip.example.com/");
  const refuses = () => { throw new Error("no storage"); };
  assert.equal(keptService({ getItem: refuses }), AUTOMATIC);
  keepService({ setItem: refuses }, AUTOMATIC);
});
