// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What the editor does to the items of a map. No imports but types: `node --test` runs it. */

import type { Item, Point } from "./keymap";

export type ItemType = Item["type"];
/** A point of an item that can be dragged. */
export type Part = "at" | "from" | "to";

export const TYPES: { type: ItemType; label: string; hint: string }[] = [
  { type: "tap", label: "Tap", hint: "A finger on the spot while the key is held" },
  { type: "stick", label: "Stick", hint: "One finger pulled towards the held keys" },
  { type: "look", label: "Look", hint: "A key captures the mouse, which drags a finger" },
  { type: "swipe", label: "Swipe", hint: "A swipe for each press" },
  { type: "button", label: "Button", hint: "A button of the gamepad" },
];

/** A new item in the middle, its keys still to be pressed (a stick starts with W A S D). */
export function newItem(type: ItemType): Item {
  const at: Point = [0.5, 0.5];
  switch (type) {
    case "tap":
      return { type, key: "", at };
    case "stick":
      return { type, up: "KeyW", down: "KeyS", left: "KeyA", right: "KeyD", at: [0.25, 0.75], radius: 0.15 };
    case "look":
      return { type, key: "", at: [0.7, 0.5], speed: 1 };
    case "swipe":
      return { type, key: "", from: [0.5, 0.7], to: [0.5, 0.3], ms: 150 };
    case "button":
      return { type, key: "", button: "BTN_A" };
  }
}

/** The slots an item takes a key in: the member and its label. */
export function keySlots(item: Item): { member: string; label: string; key: string }[] {
  if (item.type === "stick") {
    return (["up", "down", "left", "right"] as const).map((member) => ({ member, label: member, key: item[member] }));
  }
  return [{ member: "key", label: "Key", key: item.key }];
}

/** The draggable points of an item; a button has none. */
export function pointsOf(item: Item): { part: Part; at: Point }[] {
  if (item.type === "button") return [];
  if (item.type === "swipe") return [{ part: "from", at: item.from }, { part: "to", at: item.to }];
  return [{ part: "at", at: item.at }];
}

const clamp = (n: number) => Math.round(Math.max(0, Math.min(1, n)) * 1000) / 1000;

export function moved(item: Item, part: Part, to: Point): Item {
  return { ...item, [part]: [clamp(to[0]), clamp(to[1])] } as Item;
}

/** The item with `key` in `member`; another item's use of it is emptied, so a key means one thing. */
export function assigned(items: readonly Item[], index: number, member: string, key: string): Item[] {
  return items.map((item, i) => {
    const held: Record<string, unknown> = { ...item };
    for (const slot of keySlots(item)) if (slot.key === key) held[slot.member] = "";
    if (i === index) held[member] = key;
    return held as Item;
  });
}
