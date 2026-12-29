// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, events, type DownloadError, type FirstRun } from "@/shared/lib/ipc";
import { useToast } from "@/shared/ui/toaster";
import type { Library } from "../devices/use-library";
import { isPulling, itemName, reduce, remaining, type PullStates } from "./pull-state";

/** The first run: what is missing, and the pulls of it one after another. Lives with the window, not the page. */
export function useFirstRun(library: Library) {
  const { overview, refresh } = library;
  const toast = useToast();
  const [plan, setPlan] = React.useState<FirstRun | null>(null);
  const [states, dispatch] = React.useReducer(reduce, {} as PullStates);
  const [running, setRunning] = React.useState(false);
  const [checking, setChecking] = React.useState(false);
  // The first run could not be asked: the devices page then warns about everything itself.
  const [failed, setFailed] = React.useState(false);
  // Set by "Cancel": the items after the cancelled one are not started.
  const stopped = React.useRef(false);

  const check = React.useCallback(
    async (again: boolean) => {
      setChecking(true);
      try {
        setPlan(await api.firstRun(again));
        setFailed(false);
      } catch (cause) {
        setFailed(true);
        toast(errorMessage(cause), "error");
      } finally {
        setChecking(false);
      }
    },
    [toast],
  );

  // Ask again when what is installed may have changed: first overview, an import, a settings change.
  const installed = overview ? `${overview.images.length}:${overview.runtime.problems.map((problem) => problem.id).join()}` : null;
  const pulling = running || isPulling(states);
  React.useEffect(() => {
    if (installed !== null && !pulling) void check(false);
  }, [installed, pulling, check]);

  React.useEffect(() => {
    const stop = events.pullProgress((progress) => {
      dispatch({ type: "progress", progress });
      // The end of a pull this window may not have started: what is installed has changed.
      if (progress.stage === "install" && progress.percent === 100) void refresh();
    });
    return () => void stop.then((unlisten) => unlisten());
  }, [refresh]);

  const download = async () => {
    if (!plan || running) return;
    stopped.current = false;
    setRunning(true);
    try {
      for (const item of remaining(plan.items, states)) {
        if (stopped.current) break;
        const name = itemName(item);
        dispatch({ type: "started", item: name });
        try {
          await (item.kind === "runtime" ? api.runtimePull(item.version) : api.imagesPull(item.id, item.version));
          dispatch({ type: "done", item: name });
        } catch (cause) {
          dispatch({ type: "failed", item: name, error: cause as DownloadError });
          break;
        }
      }
    } finally {
      setRunning(false);
      // A runtime pack has no event of its own.
      void refresh();
    }
  };

  const cancel = async (item: string) => {
    stopped.current = true;
    const state = states[item];
    // A pull this window did not start has no call of ours to fail: its end is noted here.
    const elsewhere = state?.status === "pulling" && state.elsewhere;
    const ended = () => dispatch({ type: "failed", item, error: { kind: "cancelled", message: "", address: null } });
    try {
      await api.cancelPull(item);
      if (elsewhere) ended();
    } catch (cause) {
      if (elsewhere && (cause as DownloadError).kind === "not_found") ended();
      else toast(errorMessage(cause), "error");
    }
  };

  return { plan, pending: plan === null && !failed, states, running, checking, download, cancel, retry: () => void check(true) };
}

export type FirstRunControl = ReturnType<typeof useFirstRun>;
