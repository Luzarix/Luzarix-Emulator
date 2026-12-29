// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Turns the JSON Schema subset of `docs/api.schema.json` into TypeScript types. A keyword it does not know stops
// the generator, so that a change of the schema cannot silently lose information.

const KNOWN = new Set([
  "$ref", "$schema", "type", "const", "enum", "anyOf", "oneOf", "properties", "required", "additionalProperties",
  "items", "description", "default", "format", "minimum", "maximum", "minLength", "maxLength", "minItems",
  "maxItems", "pattern", "propertyNames", "maxProperties",
]);

export const refName = (ref) => ref.slice("#/$defs/".length);

const union = (types) => [...new Set(types)].join(" | ") || "never";

const wrapped = (type) => (/[|&]/.test(type) ? `(${type})` : type);

const key = (name) => (/^[A-Za-z_$][\w$]*$/.test(name) ? name : JSON.stringify(name));

export function docComment(text, indent) {
  if (!text) return "";
  const lines = text.replaceAll("*/", "*\\/").split("\n");
  if (lines.length === 1) return `${indent}/** ${lines[0]} */\n`;
  return `${indent}/**\n${lines.map((line) => `${indent} * ${line}`.trimEnd()).join("\n")}\n${indent} */\n`;
}

/** The TypeScript type of `schema`; `indent` is that of the line the type starts on. */
export function typeOf(schema, indent = "") {
  if (schema === true) return "unknown";
  if (schema === false) return "never";
  for (const word of Object.keys(schema)) {
    if (!KNOWN.has(word)) throw new Error(`unknown schema keyword: ${word}`);
  }
  if (schema.$ref) return refName(schema.$ref);
  if ("const" in schema) return JSON.stringify(schema.const);
  if (schema.enum) return union(schema.enum.map((value) => JSON.stringify(value)));
  const branches = schema.anyOf ?? schema.oneOf;
  if (branches) {
    const choice = union(branches.map((branch) => typeOf(branch, indent)));
    return schema.properties ? `${objectOf(schema, indent)} & ${wrapped(choice)}` : choice;
  }
  if (Array.isArray(schema.type)) {
    return union(schema.type.map((type) => typeOf({ ...schema, type }, indent)));
  }
  switch (schema.type) {
    case "string": return "string";
    case "boolean": return "boolean";
    case "null": return "null";
    case "integer":
    case "number": return "number";
    case "array": return `${wrapped(typeOf(schema.items ?? true, indent))}[]`;
    case "object": return objectOf(schema, indent);
    case undefined: return schema.properties ? objectOf(schema, indent) : "unknown";
    default: throw new Error(`unknown schema type: ${schema.type}`);
  }
}

/** The members of an object schema, one per line, each indented by `indent` and two spaces. */
export function members(schema, indent) {
  const required = new Set(schema.required ?? []);
  const inner = `${indent}  `;
  return Object.entries(schema.properties).map(([name, member]) => {
    const optional = required.has(name) ? "" : "?";
    const comment = docComment(member.description, inner);
    return `${comment}${inner}${key(name)}${optional}: ${typeOf(member, inner)};\n`;
  }).join("");
}

function objectOf(schema, indent) {
  const extra = schema.additionalProperties;
  if (!schema.properties) {
    if (extra === false) return "Record<string, never>";
    return `Record<string, ${typeOf(extra ?? true, indent)}>`;
  }
  const body = `{\n${members(schema, indent)}${indent}}`;
  return typeof extra === "object" ? `${body} & Record<string, ${typeOf(extra, indent)}>` : body;
}

/** The declaration of the definition `name`. */
export function declaration(name, schema) {
  const comment = docComment(schema.description, "");
  const plain = schema.type === "object" && schema.properties && !schema.oneOf && !schema.anyOf
    && typeof schema.additionalProperties !== "object";
  if (plain) return `${comment}export interface ${name} {\n${members(schema, "")}}\n`;
  const branches = schema.oneOf;
  if (branches && !schema.properties) {
    const lines = branches.map((branch) => {
      const { description, ...rest } = branch;
      return `${docComment(description, "  ")}  | ${typeOf(rest, "    ")}`;
    });
    return `${comment}export type ${name} =\n${lines.join("\n")};\n`;
  }
  return `${comment}export type ${name} = ${typeOf(schema)};\n`;
}
