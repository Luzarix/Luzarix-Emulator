// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Stands in for `luzd` in the start test: loaded into a second Node by NODE_OPTIONS, it serves one connection at
// LUZD_ENDPOINT and exits when that ends (or after 20 s).

import { createServer } from "node:net";
import { createInterface } from "node:readline";

if (process.env.LUZD_FAKE === "1" && process.argv.length === 1) {
  const server = createServer((socket) => {
    createInterface({ input: socket }).on("line", (line) => {
      const { id } = JSON.parse(line);
      const result = { version: "1.9", server: "fake/1", client: "test", methods: [], events: [] };
      socket.write(`${JSON.stringify({ jsonrpc: "2.0", id, result })}\n`);
    });
    socket.on("error", () => {});
    socket.on("close", () => process.exit(0));
  });
  server.listen(process.env.LUZD_ENDPOINT);
  setTimeout(() => process.exit(1), 20_000);
  await new Promise(() => {});
}
