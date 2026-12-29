// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** A key map at work: keys and mouse movement in, fingers out. Each item holds a finger of its own while it needs one;
 *  pointer 0 is the mouse's and 9 the wheel's, so the map has 1 to 8. No imports but types: `node --test` runs it. */

import type { Item, Point } from "./keymap";

export interface Touch {
  pointer: number;
  action: "down" | "move" | "up";
  x: number;
  y: number;
}

export interface Out {
  touches: Touch[];
  /** Set when the mouse is to be captured or let go. */
  lock?: boolean;
}

const FINGERS = [1, 2, 3, 4, 5, 6, 7, 8];
/** A look finger is set down again before it would leave the picture. */
const EDGE = 0.02;

interface Finger {
  pointer: number;
  at: Point;
  /** A swipe's start time. */
  since?: number;
}

export class Machine {
  private fingers = new Map<number, Finger>();
  private down = new Set<string>();
  private captured: number | null = null;
  private readonly items: readonly Item[];
  private readonly aspect: number;

  /** `aspect`: width over height of the upright picture, so a stick's circle is round. */
  constructor(items: readonly Item[], aspect: number) {
    this.items = items;
    this.aspect = aspect;
  }

  /** A swipe runs: `tick` moves it. */
  get busy(): boolean {
    return [...this.fingers.values()].some((finger) => finger.since !== undefined);
  }

  /** The gamepad buttons the held keys stand for. */
  buttons(): string[] {
    return this.items.flatMap((item) => (item.type === "button" && this.down.has(item.key) ? [item.button] : []));
  }

  key(code: string, pressed: boolean, now: number): Out {
    if (this.down.has(code) === pressed) return { touches: [] };
    if (pressed) this.down.add(code);
    else this.down.delete(code);
    const out: Out = { touches: [] };
    this.items.forEach((item, index) => {
      if (item.type === "stick") {
        if ([item.up, item.down, item.left, item.right].includes(code)) this.stick(index, item, out);
      } else if (item.key === code) {
        if (item.type === "tap") this.tap(index, item.at, pressed, out);
        if (item.type === "swipe" && pressed) this.begin(index, item.from, out, now);
        if (item.type === "look" && pressed) this.look(index, item.at, out);
      }
    });
    return out;
  }

  /** Movement of the captured mouse in fractions of the picture. */
  mouse(dx: number, dy: number): Out {
    const out: Out = { touches: [] };
    const index = this.captured;
    const item = index === null ? undefined : this.items[index];
    const finger = index === null ? undefined : this.fingers.get(index);
    if (index === null || item?.type !== "look" || !finger) return out;
    const moved = (from: Point): Point => [from[0] + dx * item.speed, from[1] + dy * item.speed];
    let to = moved(finger.at);
    if (to.some((n) => n < EDGE || n > 1 - EDGE)) {
      this.lift(index, out);
      this.begin(index, item.at, out);
      to = moved(item.at).map((n) => Math.max(EDGE, Math.min(1 - EDGE, n))) as Point;
    }
    this.move(index, to, out);
    return out;
  }

  /** Swipes move on. */
  tick(now: number): Out {
    const out: Out = { touches: [] };
    for (const [index, finger] of this.fingers) {
      const item = this.items[index];
      if (item?.type !== "swipe" || finger.since === undefined) continue;
      const part = Math.min(1, (now - finger.since) / item.ms);
      const [from, to] = [item.from, item.to];
      this.move(index, [from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part], out);
      if (part === 1) this.lift(index, out);
    }
    return out;
  }

  /** The mouse was let go from outside (Escape, the loss of the keyboard). */
  released(): Out {
    const out: Out = { touches: [] };
    if (this.captured !== null) this.lift(this.captured, out);
    this.captured = null;
    return out;
  }

  /** Lifts every finger: the window lost the keyboard, the picture turned, another app came. */
  releaseAll(): Out {
    const out: Out = { touches: [] };
    for (const index of [...this.fingers.keys()]) this.lift(index, out);
    if (this.captured !== null) out.lock = false;
    this.captured = null;
    this.down.clear();
    return out;
  }

  private tap(index: number, at: Point, pressed: boolean, out: Out) {
    if (pressed) this.begin(index, at, out);
    else this.lift(index, out);
  }

  private stick(index: number, item: Extract<Item, { type: "stick" }>, out: Out) {
    const held = (key: string) => Number(this.down.has(key));
    const x = held(item.right) - held(item.left);
    const y = held(item.down) - held(item.up);
    if (x === 0 && y === 0) return this.lift(index, out);
    if (!this.fingers.has(index)) this.begin(index, item.at, out);
    // The radius is a fraction of the picture's shorter side.
    const side = Math.min(this.aspect, 1) * item.radius;
    const length = Math.hypot(x, y);
    const clamp = (n: number) => Math.max(0, Math.min(1, n));
    this.move(index, [clamp(item.at[0] + ((x / length) * side) / this.aspect), clamp(item.at[1] + (y / length) * side)], out);
  }

  private look(index: number, at: Point, out: Out) {
    if (this.captured === index) {
      this.lift(index, out);
      this.captured = null;
      out.lock = false;
      return;
    }
    if (this.captured !== null) this.lift(this.captured, out);
    this.begin(index, at, out);
    this.captured = index;
    out.lock = true;
  }

  private begin(index: number, at: Point, out: Out, since?: number) {
    if (this.fingers.has(index)) return;
    const used = new Set([...this.fingers.values()].map((finger) => finger.pointer));
    const pointer = FINGERS.find((slot) => !used.has(slot));
    if (pointer === undefined) return;
    this.fingers.set(index, { pointer, at, since });
    out.touches.push({ pointer, action: "down", x: at[0], y: at[1] });
  }

  private move(index: number, to: Point, out: Out) {
    const finger = this.fingers.get(index);
    if (!finger) return;
    finger.at = to;
    out.touches.push({ pointer: finger.pointer, action: "move", x: to[0], y: to[1] });
  }

  private lift(index: number, out: Out) {
    const finger = this.fingers.get(index);
    if (!finger) return;
    this.fingers.delete(index);
    out.touches.push({ pointer: finger.pointer, action: "up", x: finger.at[0], y: finger.at[1] });
  }
}
