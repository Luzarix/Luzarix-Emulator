// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, readdirSync } from "node:fs";

const FOLDER = new URL("../../../docs/examples/", import.meta.url);

/** The exchanges of the service API: arrays of `{from, message}`. */
export function examples() {
  const names = readdirSync(FOLDER).filter((name) => /^api-.*\.json$/.test(name)).sort();
  return names.map((name) => ({ name, script: JSON.parse(readFileSync(new URL(name, FOLDER), "utf8")) }));
}
