// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { useToast } from "@/shared/ui/toaster";
import { useProxyRefusal } from "../proxies/use-proxy-refusal";
import { savedIpc } from "./saved-ipc";
import type { SavedStep } from "./saving";
import { SnapshotsDialog, type SnapshotsTarget } from "./snapshots-dialog";

export interface Job {
  step: SavedStep;
  name?: string;
}

const DONE: Record<Exclude<SavedStep, "suspend">, string> = { save: "saved", load: "loaded", delete: "deleted" };

export interface Saved {
  /** The long calls under way, by device; they go on when their dialog is closed. */
  jobs: ReadonlyMap<string, Job>;
  /** Grows when a call ended: what is shown may be old. */
  changed: number;
  /** Why the service refused to save a device that runs. */
  refusals: ReadonlyMap<string, string>;
  forget: (id: string) => void;
  sleep: (device: { id: string; name: string }) => void;
  /** The same for a caller that tells the outcome itself: answers why the device was refused, or `null`. */
  suspend: (id: string) => Promise<string | null>;
  snapshot: (device: { id: string; name: string }, step: Exclude<SavedStep, "suspend">, name: string) => void;
  openSnapshots: (device: SnapshotsTarget) => void;
  coldStart: (device: { id: string; name: string }) => void;
}

const Context = React.createContext<Saved | null>(null);

export function useSaved(): Saved {
  const saved = React.useContext(Context);
  if (!saved) throw new Error("No SavedProvider");
  return saved;
}

/** Sleep and snapshots of the manager window: the calls, their outcome, and the dialogs. */
export function SavedProvider({ children }: { children: React.ReactNode }) {
  const toast = useToast();
  const refusedByProxy = useProxyRefusal();
  const [jobs, setJobs] = React.useState<ReadonlyMap<string, Job>>(new Map());
  const [changed, setChanged] = React.useState(0);
  const [refusals, setRefusals] = React.useState<ReadonlyMap<string, string>>(new Map());
  const [shown, setShown] = React.useState<SnapshotsTarget | null>(null);
  const [cold, setCold] = React.useState<{ id: string; name: string } | null>(null);

  const run = React.useCallback(async <T,>(id: string, job: Job, call: () => Promise<T>): Promise<T> => {
    setJobs((all) => new Map(all).set(id, job));
    try {
      return await call();
    } finally {
      setJobs((all) => new Map([...all].filter(([key]) => key !== id)));
      setChanged((count) => count + 1);
    }
  }, []);

  const suspend = React.useCallback(
    async (id: string) => {
      const refused = plain((await run(id, { step: "suspend" }, () => savedIpc.suspend(id))) ?? "");
      if (refused) setRefusals((all) => new Map(all).set(id, refused));
      return refused || null;
    },
    [run],
  );

  const forget = React.useCallback((id: string) => {
    setRefusals((all) => (all.has(id) ? new Map([...all].filter(([key]) => key !== id)) : all));
  }, []);

  const value = React.useMemo<Saved>(() => {
    const failed = (cause: unknown) => toast(errorMessage(cause), "error");
    return {
      jobs,
      changed,
      refusals,
      forget,
      sleep: (device) => void suspend(device.id).then((refused) => refused && toast(`${device.name}: ${refused}`, "error"), failed),
      suspend,
      snapshot: (device, step, name) =>
        void run(device.id, { step, name }, () => savedIpc[step](device.id, name)).then(() => toast(`${device.name}: snapshot “${name}” ${DONE[step]}`), failed),
      openSnapshots: setShown,
      coldStart: setCold,
    };
  }, [jobs, changed, refusals, forget, run, suspend, toast]);

  const startFromScratch = async (device: { id: string; name: string }) => {
    setCold(null);
    try {
      await api.startDevice(device.id, true);
      await api.openDeviceWindow(device.id);
    } catch (cause) {
      if (!refusedByProxy(cause, device.name)) toast(errorMessage(cause), "error");
    }
    setChanged((count) => count + 1);
  };

  return (
    <Context.Provider value={value}>
      {children}
      {shown && <SnapshotsDialog device={shown} onClose={() => setShown(null)} />}
      {cold && (
        <Dialog
          open
          onOpenChange={(open) => !open && setCold(null)}
          title={`Start ${cold.name} from scratch?`}
          description="Android boots anew. What was open when the device went to sleep is lost."
          footer={
            <>
              <Button variant="ghost" onClick={() => setCold(null)}>
                Cancel
              </Button>
              <Button variant="destructive" onClick={() => startFromScratch(cold)}>
                Start from scratch
              </Button>
            </>
          }
        >
          {null}
        </Dialog>
      )}
    </Context.Provider>
  );
}
