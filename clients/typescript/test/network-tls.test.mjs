// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// TLS against a real `luzd` on loopback: the certificate is checked before anything leaves this computer.

import assert from "node:assert/strict";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { createServer } from "node:tls";

import { ApiError, Client } from "../dist/index.js";
import { luzdOnLoopback, skipWithoutLuzd } from "../testing/luzd.mjs";

const skip = skipWithoutLuzd;
let luzd;
let token;

before(async () => {
  if (skip) return;
  luzd = await luzdOnLoopback();
  ({ token } = await luzd.admin.call("access.add", { name: "typescript" }));
});
after(() => luzd?.stop());

const connect = (certificate, address = luzd.address, given = token) =>
  Client.connectNetwork({ client: "test/1.0", address, token: given, certificate });

const refused = (kind) => (error) => {
  assert.ok(error instanceof ApiError, String(error));
  assert.equal(error.kind, kind, error.message);
  assert.ok(!error.message.includes(token));
  return true;
};

test("signs in with the fingerprint, with the file and with the PEM text", { skip }, async () => {
  const { certificate_file: file, certificate_sha256: sha256 } = luzd.network;
  const colons = sha256.toUpperCase().match(/../g).join(":");
  for (const certificate of [{ sha256 }, { sha256: colons }, { file }, { pem: readFileSync(file, "utf8") }]) {
    const client = await connect(certificate);
    assert.deepEqual((await client.call("devices.list")).devices, []);
    assert.ok(!client.hello.methods.includes("access.list"));
    await assert.rejects(client.call("access.list"), refused("not_permitted"));
    client.close();
  }
});

test("a token tells its level and what the client may call", { skip }, async () => {
  const added = await luzd.admin.call("access.add", { name: "viewer", rights: "view" });
  const client = await connect({ sha256: luzd.network.certificate_sha256 }, luzd.address, added.token);
  assert.equal(client.rights, "view");
  assert.ok(client.may("devices.list") && !client.may("devices.start"));
  await assert.rejects(client.call("devices.start", { device: "Phone 1" }), refused("not_permitted"));
  client.close();
  assert.equal(luzd.admin.rights, undefined);
  assert.ok(luzd.admin.may("access.add"));
});

test("a removed token is not accepted and its connection ends", { skip }, async () => {
  const added = await luzd.admin.call("access.add", { name: "short" });
  const certificate = { sha256: luzd.network.certificate_sha256 };
  const client = await connect(certificate, luzd.address, added.token);
  const waiting = client.waitFor("device.state", () => true, 20_000);
  const lost = assert.rejects(waiting, refused("transport"));
  await luzd.admin.call("access.remove", { name: "short" });
  await lost;
  await assert.rejects(connect(certificate, luzd.address, added.token), refused("unauthorized"));
});

test("a change of the network setting ends connections as lost ones, not as a wrong token", { skip }, async () => {
  const certificate = { sha256: luzd.network.certificate_sha256 };
  const client = await connect(certificate);
  const waiting = client.waitFor("device.state", () => true, 20_000);
  const listen = luzd.network.listening;
  const lost = assert.rejects(waiting, refused("transport"));
  await luzd.admin.call("access.set_network", { listen, tls: true });
  await lost;
  await assert.rejects(client.call("devices.list"), refused("transport"));
  const again = await connect(certificate);
  again.close();
});

test("a server with another certificate gets no byte of HTTP", { skip }, async (context) => {
  const folder = dirname(luzd.network.certificate_file);
  let received = "";
  // A server of our own that only reads: what arrives after the handshake is what the client sent.
  const server = createServer({ cert: readFileSync(join(folder, "certificate.pem")),
    key: readFileSync(join(folder, "key.pem")) }, (socket) => {
    socket.on("data", (data) => {
      received += data;
      socket.destroy();
    });
    socket.on("error", () => {});
  });
  server.on("tlsClientError", () => {});
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  context.after(() => server.close());
  const address = `127.0.0.1:${server.address().port}`;
  await assert.rejects(connect({ sha256: "0".repeat(64) }, address), refused("untrusted"));
  await assert.rejects(connect(undefined, address), refused("untrusted"));
  await new Promise((resolve) => setTimeout(resolve, 300));
  assert.equal(received, "");
  // The control: with the right pin the same server does get the request, so the silence above means something.
  await assert.rejects(connect({ sha256: luzd.network.certificate_sha256 }, address), refused("transport"));
  assert.match(received, /^GET \/lea\/1 /);
});
