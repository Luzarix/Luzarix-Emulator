// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The checked-in types are those of the schema.

import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { OUTPUT, generate, readSchema } from "../scripts/generate-types.mjs";
import { typeOf } from "../scripts/schema-to-ts.mjs";

test("src/generated is not stale (npm run generate)", () => {
  const expected = generate(readSchema());
  assert.deepEqual(readdirSync(OUTPUT).sort(), [...expected.keys()].sort());
  for (const [name, text] of expected) {
    assert.equal(readFileSync(join(OUTPUT, name), "utf8").replaceAll("\r\n", "\n"), text, name);
  }
});

test("no generated file is over 300 lines", () => {
  for (const [name, text] of generate(readSchema())) assert.ok(text.split("\n").length <= 301, name);
});

test("the generator stops at a keyword it does not know", () => {
  assert.throws(() => typeOf({ type: "array", prefixItems: [] }), /prefixItems/);
});
