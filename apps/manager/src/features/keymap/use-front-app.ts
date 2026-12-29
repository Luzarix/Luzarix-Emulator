// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { inputIpc } from "../device/input-ipc";
import { keymapIpc } from "./keymap-ipc";

/** Reading the device's UI tree costs it a little: not more often than this. */
const EVERY_MS = 2000;

/** The package of the app in front, while `watching` and the window is in front. */
export function useFrontApp(id: string, watching: boolean): { app: string | null; problem: string | null } {
  const [app, setApp] = React.useState<string | null>(null);
  const [problem, setProblem] = React.useState<string | null>(null);
  React.useEffect(() => {
    if (!watching) return;
    let stopped = false;
    let timer = 0;
    let generation: number | undefined;
    const look = async () => {
      try {
        // The first look reads even from behind: the strip was just opened.
        if (generation === undefined || (await inputIpc.inFront())) {
          const front = await keymapIpc.appInFront(id, generation);
          generation = front.generation;
          if (!stopped && front.package) setApp(front.package);
          if (!stopped) setProblem(null);
        }
      } catch (cause) {
        if (!stopped) setProblem(errorMessage(cause));
      }
      if (!stopped) timer = window.setTimeout(look, EVERY_MS);
    };
    void look();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [id, watching]);
  return { app, problem };
}
