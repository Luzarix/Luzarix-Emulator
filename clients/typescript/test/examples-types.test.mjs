// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The compiler checks every message of the examples against the generated types (unknown members included).

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { examples } from "../testing/examples.mjs";

const OUT = fileURLToPath(new URL(".out/", import.meta.url));

function source() {
  const lines = ['import type { ErrorObject, Events, Methods } from "../../dist/index.js";'];
  let count = 0;
  const check = (type, value) => lines.push(`export const v${count++}: ${type} = ${JSON.stringify(value)};`);
  for (const { name, script } of examples()) {
    const methods = new Map();
    lines.push(`// ${name}`);
    for (const { from, message } of script) {
      const method = JSON.stringify(message.method ?? methods.get(message.id));
      if (from === "client") {
        methods.set(message.id, message.method);
        if (message.params !== undefined) check(`Methods[${method}]["params"]`, message.params);
      } else if (message.method) check(`Events[${method}]`, message.params);
      else if (message.error) check("ErrorObject", message.error);
      else check(`Methods[${method}]["result"]`, message.result);
    }
  }
  return lines.join("\n");
}

test("the examples have the generated types", () => {
  rmSync(OUT, { recursive: true, force: true });
  mkdirSync(OUT);
  writeFileSync(`${OUT}examples.ts`, source());
  const tsc = createRequire(import.meta.url).resolve("typescript/bin/tsc");
  const options = ["--noEmit", "--strict", "--target", "es2022", "--module", "nodenext", "--types", "node"];
  const run = spawnSync(process.execPath, [tsc, ...options, `${OUT}examples.ts`], { encoding: "utf8" });
  assert.equal(run.status, 0, run.stdout);
});
