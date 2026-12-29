// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { fromStandard, GamepadSender, REST, withButtons, type PadState } from "./gamepad";
import { inputIpc } from "./input-ipc";

/** How often the window asks whether it is in front. */
const FOCUS_EVERY_MS = 150;

function standardPad(): Gamepad | undefined {
  return navigator.getGamepads().find((pad): pad is Gamepad => pad?.mapping === "standard" && pad.connected);
}

/** A gamepad with the standard mapping is plugged into the computer. */
function useConnected(): boolean {
  const [connected, setConnected] = React.useState(() => Boolean(standardPad()));
  React.useEffect(() => {
    const look = () => setConnected(Boolean(standardPad()));
    window.addEventListener("gamepadconnected", look);
    window.addEventListener("gamepaddisconnected", look);
    look();
    return () => {
      window.removeEventListener("gamepadconnected", look);
      window.removeEventListener("gamepaddisconnected", look);
    };
  }, []);
  return connected;
}

/**
 * Sends the computer's gamepad, with the buttons a key map holds (`mapped`), to the device while the window is in front.
 * Runs only for a device with a gamepad and while there is something to read: a pad, or a map with button items.
 * Leaving the window releases everything.
 */
export function useGamepad(id: string, enabled: boolean, mapped: React.RefObject<readonly string[]>, mapsButtons: boolean): boolean {
  const connected = useConnected();
  const active = enabled && (connected || mapsButtons);
  React.useEffect(() => {
    if (!active) return;
    const sender = new GamepadSender();
    let front = false;
    let frame = 0;
    const send = (state: PadState) => {
      const next = sender.next(state, performance.now());
      if (next) void inputIpc.gamepad(id, next).catch(() => undefined);
    };
    const read = () => {
      const pad = standardPad();
      send(front ? withButtons(pad ? fromStandard(pad) : REST, mapped.current ?? []) : REST);
      frame = requestAnimationFrame(read);
    };
    const look = () => void inputIpc.inFront().then((now) => (front = now)).catch(() => (front = false));
    look();
    const timer = window.setInterval(look, FOCUS_EVERY_MS);
    frame = requestAnimationFrame(read);
    return () => {
      cancelAnimationFrame(frame);
      window.clearInterval(timer);
      // The gamepad left, or the device stops: nothing stays held.
      void inputIpc.gamepad(id, REST).catch(() => undefined);
    };
  }, [id, active, mapped]);
  return enabled && connected;
}
