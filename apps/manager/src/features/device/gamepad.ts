// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** A browser gamepad as `input.gamepad` of LVMP (ADR 0042) and when it is sent. No imports: `node --test` runs it. */

export interface PadState {
  buttons: string[];
  axes: Record<string, number>;
}

/** What `navigator.getGamepads()` gives for the standard mapping. */
export interface StandardPad {
  buttons: readonly { pressed: boolean; value: number }[];
  axes: readonly number[];
}

export const REST: PadState = { buttons: [], axes: {} };

/** A stick this close to its middle is in the middle. */
export const DEAD_ZONE = 0.08;

/** The standard mapping's button numbers; 6, 7 are the triggers, 12 to 15 the directional pad. */
const NAMES: Record<number, string> = {
  0: "BTN_A",
  1: "BTN_B",
  2: "BTN_X",
  3: "BTN_Y",
  4: "BTN_TL",
  5: "BTN_TR",
  8: "BTN_SELECT",
  9: "BTN_START",
  10: "BTN_THUMBL",
  11: "BTN_THUMBR",
  16: "BTN_MODE",
};

export const BUTTON_NAMES: string[] = Object.values(NAMES);

const rounded = (value: number) => Math.round(Math.max(-1, Math.min(1, value)) * 1000) / 1000;

function set(axes: Record<string, number>, name: string, value: number) {
  const held = rounded(value);
  if (held !== 0) axes[name] = held;
}

function stick(axes: Record<string, number>, names: [string, string], x: number, y: number) {
  if (Math.hypot(x, y) < DEAD_ZONE) return;
  set(axes, names[0], x);
  set(axes, names[1], y);
}

export function fromStandard(pad: StandardPad): PadState {
  const buttons: string[] = [];
  const axes: Record<string, number> = {};
  const pressed = (index: number) => Boolean(pad.buttons[index]?.pressed);
  for (const [index, name] of Object.entries(NAMES)) {
    if (pressed(Number(index))) buttons.push(name);
  }
  set(axes, "ABS_BRAKE", pad.buttons[6]?.value ?? 0);
  set(axes, "ABS_GAS", pad.buttons[7]?.value ?? 0);
  set(axes, "ABS_HAT0X", Number(pressed(15)) - Number(pressed(14)));
  set(axes, "ABS_HAT0Y", Number(pressed(13)) - Number(pressed(12)));
  stick(axes, ["ABS_X", "ABS_Y"], pad.axes[0] ?? 0, pad.axes[1] ?? 0);
  stick(axes, ["ABS_Z", "ABS_RZ"], pad.axes[2] ?? 0, pad.axes[3] ?? 0);
  return { buttons, axes };
}

/** The gamepad with the buttons a key map holds. */
export function withButtons(state: PadState, more: readonly string[]): PadState {
  if (more.length === 0) return state;
  return { buttons: [...new Set([...state.buttons, ...more])], axes: state.axes };
}

export function holds(state: PadState): boolean {
  return state.buttons.length > 0 || Object.keys(state.axes).length > 0;
}

/** At most 120 a second; a held state is told again once a second, as it lasts 3 seconds in the device. */
export const MIN_GAP_MS = 1000 / 120;
export const REPEAT_MS = 1000;

const key = (state: PadState) => JSON.stringify([[...state.buttons].sort(), state.axes]);

export class GamepadSender {
  private sent = key(REST);
  private holding = false;
  private at = -Infinity;

  /** What to send now for the gamepad's `state`, or `null`. */
  next(state: PadState, now: number): PadState | null {
    const text = key(state);
    const since = now - this.at;
    if (text === this.sent ? !(this.holding && since >= REPEAT_MS) : since < MIN_GAP_MS) return null;
    this.sent = text;
    this.holding = holds(state);
    this.at = now;
    return state;
  }
}
