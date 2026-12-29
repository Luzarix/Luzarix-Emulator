// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// A real `luzd` for the network tests: its own data folder, its own pipe, loopback only. Needs `LUZD_EXE`; it never
// touches the service of the user.

import { existsSync } from "node:fs";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

import { Client } from "../dist/index.js";
import { freshEndpoint } from "./support.mjs";

const program = process.env["LUZD_EXE"];
export const skipWithoutLuzd = program && existsSync(program) ? false : "needs LUZD_EXE (a built luzd)";

export async function freePort() {
  const server = createServer().listen(0, "127.0.0.1");
  await new Promise((resolve) => server.once("listening", resolve));
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
}

/** Starts the service listening on loopback; `admin` is a client on its pipe. */
export async function luzdOnLoopback({ tls = true, origins = [] } = {}) {
  const folder = await mkdtemp(join(tmpdir(), "lea-net-"));
  const config = join(folder, "config");
  await mkdir(config);
  const port = await freePort();
  const none = join(folder, "none");
  await writeFile(join(config, "settings.json"), JSON.stringify({ images_dir: none, runtime_dir: folder,
    crosvm: none, python: "python", network: { listen: `127.0.0.1:${port}`, tls, origins } }));
  const endpoint = freshEndpoint();
  Object.assign(process.env, { LUZD_DATA_DIR: join(folder, "data"), LUZD_CONFIG_DIR: config,
    LUZD_ENDPOINT: endpoint });
  const admin = await Client.connect({ client: "test/1.0", endpoint, luzd: program });
  const stop = async () => {
    await admin.call("service.shutdown", { stop_devices: true }).catch(() => {});
    admin.close();
    for (let attempt = 0; attempt < 50; attempt++) {
      try {
        return await rm(folder, { recursive: true, force: true });
      } catch {
        await sleep(100);
      }
    }
  };
  try {
    const { network } = await admin.call("access.list");
    if (!network.listening) throw new Error(`luzd does not listen: ${network.problem}`);
    return { admin, network, address: `${tls ? "wss" : "ws"}://${network.listening}`, stop };
  } catch (error) {
    await stop();
    throw error;
  }
}
