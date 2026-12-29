// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { BUTTON_NAMES } from "../device/gamepad";
import { boundKeys, parseMap, type Keymap } from "./keymap";
import { keymapIpc, type KeyNotice } from "./keymap-ipc";
import { Machine, type Out } from "./machine";

/** How often a running swipe moves. */
const SWIPE_STEP_MS = 8;
/** The screen surface may still be on its way (the device just started). */
const RETRY_MS = 500;

/** The map of the app in front, as kept; `reload` reads it again after the editor. */
export function useMapOf(app: string | null) {
  const [map, setMap] = React.useState<Keymap | null>(null);
  const [problem, setProblem] = React.useState<string | null>(null);
  const [version, setVersion] = React.useState(0);
  React.useEffect(() => {
    let current = true;
    setMap(null);
    setProblem(null);
    if (!app) return;
    keymapIpc
      .load(app)
      .then((text) => current && setMap(text === null ? null : parseMap(text, app, BUTTON_NAMES)))
      .catch((cause) => current && setProblem(errorMessage(cause)));
    return () => {
      current = false;
    };
  }, [app, version]);
  const reload = React.useCallback(() => setVersion((n) => n + 1), []);
  return { map, problem, reload };
}

/**
 * Runs a map: the screen surface gives its keys, the machine answers with fingers. Every finger is lifted when the
 * window loses the keyboard, the picture turns, another app comes or the map is switched off. `mapped` receives the
 * gamepad buttons the held keys stand for. `aspect`: width over height of the upright picture.
 */
export function useMachine(id: string, map: Keymap | null, aspect: number, mapped: React.RefObject<readonly string[]>, onError: (message: string) => void) {
  React.useEffect(() => {
    if (!map || map.items.length === 0) return;
    const machine = new Machine(map.items, aspect);
    let stopped = false;
    let swipe = 0;
    let retry = 0;
    const fail = (cause: unknown) => onError(errorMessage(cause));
    const apply = (out: Out) => {
      mapped.current = machine.buttons();
      if (out.touches.length) void keymapIpc.touch(id, out.touches).catch(fail);
      if (out.lock !== undefined) void keymapIpc.lock(id, out.lock).catch(fail);
      if (machine.busy && !swipe) swipe = window.setInterval(() => apply(machine.tick(performance.now())), SWIPE_STEP_MS);
      if (!machine.busy && swipe) {
        window.clearInterval(swipe);
        swipe = 0;
      }
    };
    const take = (notice: KeyNotice) => {
      if (notice.type === "key") apply(machine.key(notice.code, notice.down, performance.now()));
      else if (notice.type === "look") apply(machine.mouse(notice.dx, notice.dy));
      else apply(notice.type === "released" ? machine.released() : machine.releaseAll());
    };
    const listening = keymapIpc.notices(take);
    const bind = () => {
      keymapIpc.keys(id, boundKeys(map.items)).catch(() => {
        if (!stopped) retry = window.setTimeout(bind, RETRY_MS);
      });
    };
    // Bound once the window listens, so no key is lost.
    void listening.then(() => stopped || bind());
    return () => {
      stopped = true;
      window.clearTimeout(retry);
      apply(machine.releaseAll());
      window.clearInterval(swipe);
      mapped.current = [];
      void listening.then((stop) => stop());
      void keymapIpc.keys(id, []).catch(() => undefined);
    };
  }, [id, map, aspect, mapped, onError]);
}
