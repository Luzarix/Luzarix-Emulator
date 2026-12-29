// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { plan, type Job } from "./drop-plan";
import { transfers } from "./transfer-ipc";
import { NO_AGENT, inWords, type Refusal } from "./transfer-reasons";

export interface Active {
  request: string;
  kind: "install" | "copy";
  name: string;
  percent: number;
  /** Jobs that wait behind this one. */
  waiting: number;
}

export interface Note {
  id: number;
  tone: "info" | "error";
  message: string;
}

const NOTE_MS = { info: 5000, error: 12000 };

/** The transfers of one device window: dropped files run one after another; each ends in a note. */
export function useTransfers(device: string, running: boolean, agent: boolean) {
  const [active, setActive] = React.useState<Active | null>(null);
  const [notes, setNotes] = React.useState<Note[]>([]);
  const queue = React.useRef<Exclude<Job, { kind: "refuse" }>[]>([]);
  const current = React.useRef<string | null>(null);
  const busy = React.useRef(false);
  const next = React.useRef(1);

  const note = React.useCallback((message: string, tone: Note["tone"] = "info") => {
    const id = next.current++;
    setNotes((list) => [...list.slice(-2), { id, tone, message }]);
    window.setTimeout(() => setNotes((list) => list.filter((item) => item.id !== id)), NOTE_MS[tone]);
  }, []);

  React.useEffect(() => {
    const listening = transfers.progress((progress) => {
      setActive((now) => (now && now.request === progress.id ? { ...now, percent: progress.percent } : now));
    });
    return () => void listening.then((stop) => stop());
  }, []);

  const work = React.useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    for (let job = queue.current.shift(); job; job = queue.current.shift()) {
      const request = `mgr-${crypto.randomUUID()}`;
      current.current = request;
      setActive({ request, kind: job.kind, name: job.name, percent: 0, waiting: queue.current.length });
      try {
        if (job.kind === "install") {
          const done = await transfers.install(device, job.files, request);
          const app = done.package || job.name;
          const version = done.version_name ? ` ${done.version_name}` : "";
          note(`${done.updated ? "Updated" : "Installed"} ${app}${version}`);
        } else {
          const done = await transfers.put(device, job.files[0], request);
          note(`${done.name} is in Download`);
        }
      } catch (cause) {
        const refusal = cause as Refusal;
        note(`${job.name}: ${inWords(refusal)}`, refusal.detail === "cancelled" ? "info" : "error");
      }
    }
    current.current = null;
    busy.current = false;
    setActive(null);
  }, [device, note]);

  const add = React.useCallback(
    (paths: string[]) => {
      if (!paths.length) return;
      if (!running) return note("Android is not ready yet", "error");
      if (!agent) return note(NO_AGENT, "error");
      for (const job of plan(paths)) {
        if (job.kind === "refuse") note(`${job.name}: ${job.reason}`, "error");
        else queue.current.push(job);
      }
      setActive((now) => now && { ...now, waiting: queue.current.length });
      void work();
    },
    [running, agent, note, work],
  );

  /** Stops the running transfer and forgets the ones that wait. */
  const cancel = React.useCallback(() => {
    queue.current = [];
    setActive((now) => now && { ...now, waiting: 0 });
    // Refused when the transfer already ended; nothing to say then.
    if (current.current) transfers.cancel(device, current.current).catch(() => {});
  }, [device]);

  const pick = React.useCallback(() => {
    transfers
      .pickApps()
      .then(add)
      .catch((cause) => note(inWords(cause as Refusal), "error"));
  }, [add, note]);

  return { active, notes, note, add, cancel, pick };
}
