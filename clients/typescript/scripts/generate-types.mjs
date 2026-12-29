// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Writes `src/generated/` from `docs/api.schema.json`: the types of `lea/1`, the method and event maps and the
// API versions. Run after every change of the schema: `npm run generate`.

import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { declaration, refName } from "./schema-to-ts.mjs";

export const SCHEMA = fileURLToPath(new URL("../../../docs/api.schema.json", import.meta.url));
export const OUTPUT = fileURLToPath(new URL("../src/generated/", import.meta.url));

const LINE_LIMIT = 290;
const HEADER = `// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.
`;
// The file a method's or event's types go to, when it is not named like its prefix.
const FILE_OF = {
  image: "images", layer: "layers", device: "devices", catalog: "downloads", runtime: "downloads", pull: "downloads",
};

function references(node, found = []) {
  if (Array.isArray(node)) node.forEach((item) => references(item, found));
  else if (node && typeof node === "object") {
    if (typeof node.$ref === "string") found.push(refName(node.$ref));
    Object.values(node).forEach((value) => references(value, found));
  }
  return found;
}

/** Which file each definition goes to: the first group, in order, whose types reach it. */
function assign(schema) {
  const groups = new Map([
    ["errors", ["ErrorObject", "ErrorData", "ErrorKind", "Id", "RequestId"]],
    ["config", ["DeviceConfig"]],
  ]);
  for (const table of [schema["x-lea-methods"], schema["x-lea-events"]]) {
    for (const [name, shape] of Object.entries(table)) {
      const prefix = name.split(".")[0];
      const file = FILE_OF[prefix] ?? prefix;
      groups.set(file, [...(groups.get(file) ?? []), ...references(shape)]);
    }
  }
  const files = new Map();
  const taken = new Set();
  for (const [file, roots] of groups) {
    const queue = [...roots];
    const names = [];
    while (queue.length) {
      const name = queue.shift();
      if (taken.has(name)) continue;
      if (!schema.$defs[name]) throw new Error(`no definition ${name}`);
      taken.add(name);
      names.push(name);
      queue.push(...references(schema.$defs[name]));
    }
    if (names.length) files.set(file, names.sort());
  }
  return files;
}

/** Splits a group's declarations into files under the line limit (`devices`, `devices-2`, …). */
function split(files, defs) {
  const parts = new Map();
  for (const [file, names] of files) {
    let part = 1;
    let lines = 0;
    for (const name of names) {
      const text = declaration(name, defs[name]);
      const size = text.split("\n").length;
      if (lines && lines + size > LINE_LIMIT - 20) [part, lines] = [part + 1, 0];
      const target = part === 1 ? file : `${file}-${part}`;
      parts.set(target, [...(parts.get(target) ?? []), { name, text, uses: references(defs[name]) }]);
      lines += size;
    }
  }
  return parts;
}

function imports(used, home, own) {
  const from = new Map();
  for (const name of [...new Set(used)].sort()) {
    const file = home.get(name);
    if (file !== own) from.set(file, [...(from.get(file) ?? []), name]);
  }
  return [...from].sort().map(([file, names]) => {
    const line = `import type { ${names.join(", ")} } from "./${file}.js";`;
    if (line.length <= 118) return `${line}\n`;
    return `import type {\n${names.map((name) => `  ${name},\n`).join("")}} from "./${file}.js";\n`;
  }).join("");
}

function methodMaps(schema, home) {
  const used = [];
  const named = (shape, fallback) => {
    if (shape === null) return "undefined";
    if (shape === true) return fallback;
    used.push(refName(shape.$ref));
    return refName(shape.$ref);
  };
  const methods = Object.entries(schema["x-lea-methods"]).map(([name, shape]) =>
    `  "${name}": { params: ${named(shape.params, "unknown")}; result: ${named(shape.result, "unknown")} };\n`);
  const events = Object.entries(schema["x-lea-events"]).map(([name, shape]) =>
    `  "${name}": ${named(shape.params, "unknown")};\n`);
  const withParams = Object.entries(schema["x-lea-methods"]).filter(([, shape]) => shape.params !== null)
    .map(([name]) => `  "${name}",\n`);
  const version = schema["x-lea-version"];
  const [major, minor] = version.split(".").map(Number);
  const versions = Array.from({ length: minor + 1 }, (_, i) => `"${major}.${i}"`).join(", ");
  return `${HEADER}\n${imports(used, home, "methods")}
/** The API version of the schema these types come from. */
export const API_VERSION = "${version}";

/** Every version the client speaks, oldest first; the service picks the highest it has. */
export const API_VERSIONS: readonly string[] = [${versions}];

/** Every method: its params (\`undefined\`: none) and its result. */
export interface Methods {
${methods.join("")}}

/** Every event and its payload. */
export interface Events {
${events.join("")}}

/** Methods whose request carries \`params\`: an empty object when the caller gives none. */
export const METHODS_WITH_PARAMS: ReadonlySet<string> = new Set([
${withParams.join("")}]);
`;
}

/** File name to content of everything in `src/generated/`. */
export function generate(schema) {
  const parts = split(assign(schema), schema.$defs);
  const home = new Map([...parts].flatMap(([file, items]) => items.map((item) => [item.name, file])));
  const output = new Map();
  for (const [file, items] of parts) {
    const head = imports(items.flatMap((item) => item.uses), home, file);
    const body = items.map((item) => item.text).join("\n");
    output.set(`${file}.ts`, `${HEADER}\n${head}${head ? "\n" : ""}${body}`);
  }
  output.set("methods.ts", methodMaps(schema, home));
  const exports = [...parts.keys()].sort().map((file) => `export type * from "./${file}.js";\n`);
  output.set("index.ts", `${HEADER}\n${exports.join("")}export * from "./methods.js";\n`);
  return output;
}

export const readSchema = () => JSON.parse(readFileSync(SCHEMA, "utf8"));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const output = generate(readSchema());
  mkdirSync(OUTPUT, { recursive: true });
  for (const name of readdirSync(OUTPUT)) {
    if (!output.has(name)) rmSync(join(OUTPUT, name));
  }
  for (const [name, text] of output) writeFileSync(join(OUTPUT, name), text);
  console.log(`types: ${output.size} files from lea/${readSchema()["x-lea-version"]}`);
}
