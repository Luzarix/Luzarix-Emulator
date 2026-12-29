// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** A key map, `luz_keymap/1` (ADR 0042), and its checks. Points are fractions of the upright picture. Keys are
 *  `KeyboardEvent.code` names and `MouseLeft`, `MouseRight`, `MouseMiddle`. No imports: `node --test` runs it. */

export type Point = [number, number];

export type Item =
  | { type: "tap"; key: string; at: Point }
  | { type: "stick"; up: string; down: string; left: string; right: string; at: Point; radius: number }
  | { type: "look"; key: string; at: Point; speed: number }
  | { type: "swipe"; key: string; from: Point; to: Point; ms: number }
  | { type: "button"; key: string; button: string };

export interface Keymap {
  format: "luz_keymap/1";
  package: string;
  name: string;
  items: Item[];
}

export const FORMAT = "luz_keymap/1";
export const MAX_ITEMS = 64;

export function emptyMap(packageName: string): Keymap {
  return { format: FORMAT, package: packageName, name: packageName, items: [] };
}

/** The keys an item listens to. */
export function keysOf(item: Item): string[] {
  return item.type === "stick" ? [item.up, item.down, item.left, item.right] : [item.key];
}

export function boundKeys(items: readonly Item[]): string[] {
  return [...new Set(items.flatMap(keysOf))].filter(Boolean);
}

const isPoint = (value: unknown): value is Point =>
  Array.isArray(value) && value.length === 2 && value.every((n) => typeof n === "number" && n >= 0 && n <= 1);

const isNumber = (value: unknown, lowest: number, highest: number) => typeof value === "number" && value >= lowest && value <= highest;

function itemProblem(item: Record<string, unknown>, buttons: readonly string[]): string | null {
  const need = (ok: boolean, what: string) => (ok ? null : what);
  switch (item.type) {
    case "tap":
      return need(isPoint(item.at), "\"at\" is not a point of the picture");
    case "stick":
      return need(isPoint(item.at), "\"at\" is not a point of the picture") ?? need(isNumber(item.radius, 0.01, 0.5), "\"radius\" is from 0.01 to 0.5");
    case "look":
      return need(isPoint(item.at), "\"at\" is not a point of the picture") ?? need(isNumber(item.speed, 0.1, 10), "\"speed\" is from 0.1 to 10");
    case "swipe":
      return need(isPoint(item.from) && isPoint(item.to), "\"from\" and \"to\" are points of the picture") ?? need(isNumber(item.ms, 16, 5000), "\"ms\" is from 16 to 5000");
    case "button":
      return need(buttons.includes(item.button as string), "\"button\" is not a gamepad button");
    default:
      return "an unknown \"type\"";
  }
}

/** Why the map cannot be used; `null` when it can. `buttons`: the gamepad's button names. */
export function problemOf(map: unknown, buttons: readonly string[]): string | null {
  if (typeof map !== "object" || map === null) return "A key map is a JSON object";
  const { format, package: name, items } = map as Record<string, unknown>;
  if (format !== FORMAT) return `The format is not ${FORMAT}`;
  if (typeof name !== "string" || !name) return "The map names no app (\"package\")";
  if (!Array.isArray(items) || items.length > MAX_ITEMS) return `"items" is a list of at most ${MAX_ITEMS}`;
  const taken = new Set<string>();
  for (const [index, item] of items.entries()) {
    if (typeof item !== "object" || item === null) return `Item ${index + 1} is not an object`;
    const problem = itemProblem(item as Record<string, unknown>, buttons);
    if (problem) return `Item ${index + 1}: ${problem}`;
    for (const key of keysOf(item as Item)) {
      if (typeof key !== "string" || !key) return `Item ${index + 1} has no key yet`;
      if (key === "Escape") return "Escape stays Back";
      if (taken.has(key)) return `${key} is used twice`;
      taken.add(key);
    }
  }
  return null;
}

/** The map of a file's text, for the app `packageName`; throws with the reason. */
export function parseMap(text: string, packageName: string, buttons: readonly string[]): Keymap {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    throw new Error("The file is not JSON");
  }
  const problem = problemOf(value, buttons);
  if (problem) throw new Error(problem);
  const map = value as Keymap;
  // An imported map of another app is taken for this one.
  return { format: FORMAT, package: packageName, name: typeof map.name === "string" ? map.name : packageName, items: map.items };
}

export function textOfMap(map: Keymap): string {
  return JSON.stringify(map, null, 2);
}

/** A key's name for people. */
export function keyLabel(code: string): string {
  const named: Record<string, string> = { MouseLeft: "LMB", MouseRight: "RMB", MouseMiddle: "MMB", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };
  return named[code] ?? code.replace(/^Key|^Digit/, "").replace(/^Numpad/, "Num ");
}
