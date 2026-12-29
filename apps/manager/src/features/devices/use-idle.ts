// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { invoke } from "@tauri-apps/api/core";

/** A device is asked no more often than this. */
const EVERY_MS = 10_000;

interface Answer {
  at: number;
  idle: boolean;
}

// Kept outside the page: coming back to it does not ask again at once.
const answers = new Map<string, Answer>();

/** Which of the running devices are idle, asked while the page is in sight. A device that cannot tell is not. */
export function useIdle(running: string[]): Set<string> {
  const [, answered] = React.useReducer((count: number) => count + 1, 0);
  const ids = running.join(",");

  React.useEffect(() => {
    // A device that stopped starts afresh.
    for (const id of answers.keys()) if (!ids.includes(id)) answers.delete(id);
    if (!ids) return;
    const ask = () => {
      if (document.visibilityState !== "visible") return;
      for (const id of ids.split(",")) {
        const last = answers.get(id);
        if (last && Date.now() - last.at < EVERY_MS) continue;
        answers.set(id, { at: Date.now(), idle: last?.idle ?? false });
        invoke<boolean | null>("device_idle", { id })
          .catch(() => null)
          .then((idle) => {
            answers.set(id, { at: Date.now(), idle: idle === true });
            answered();
          });
      }
    };
    ask();
    // A second short of the pause, so that an answer a moment old does not make it wait twice as long.
    const timer = window.setInterval(ask, EVERY_MS + 1000);
    document.addEventListener("visibilitychange", ask);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", ask);
    };
  }, [ids]);

  return new Set(running.filter((id) => answers.get(id)?.idle));
}
