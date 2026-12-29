// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, type Device } from "@/shared/lib/ipc";
import { useToast } from "@/shared/ui/toaster";
import { proxyRefusal } from "../proxies/refusal";
import { useSaved } from "../saved/saved-provider";
import { resultText, type BulkAction } from "./bulk";

export interface BulkWork {
  action: BulkAction;
  /** Which one of them it is at, from 1. */
  at: number;
  of: number;
}

/** Does one thing with several devices, one after the other, and says what came of it. `remove` deletes one of them. */
export function useBulk(remove: (id: string) => Promise<void>) {
  const toast = useToast();
  const { suspend } = useSaved();
  const [work, setWork] = React.useState<BulkWork | null>(null);
  const stopped = React.useRef(false);

  /** Answers with those that were refused. */
  const run = async (action: BulkAction, devices: readonly Device[]): Promise<string[]> => {
    const calls: Record<BulkAction, (id: string) => Promise<unknown>> = { start: (id) => api.startDevice(id), sleep: suspend, stop: (id) => api.stopDevice(id), delete: remove };
    const refused: { id: string; name: string; why: string }[] = [];
    let begun = 0;
    stopped.current = false;
    for (const { id, name } of devices) {
      if (stopped.current) break;
      begun += 1;
      setWork({ action, at: begun, of: devices.length });
      try {
        const why = await calls[action](id);
        if (action === "sleep" && why) refused.push({ id, name, why: String(why) });
      } catch (cause) {
        refused.push({ id, name, why: proxyRefusal(cause) ?? errorMessage(cause) });
      }
    }
    setWork(null);
    toast(resultText(action, { done: begun - refused.length, refused, left: devices.length - begun }), refused.length > 0 ? "error" : "info");
    return refused.map(({ id }) => id);
  };
  return { work, run, stop: () => void (stopped.current = true) };
}
