// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errorMessage, events, type Overview, type StateReport, type StopCause } from "@/shared/lib/ipc";
import { inTurn } from "@/shared/lib/in-turn";
import { useToast } from "@/shared/ui/toaster";
import { useDiagnosis } from "../diagnosis/diagnosis-provider";
import { useSaved } from "../saved/saved-provider";
import { refusedStart } from "../saved/saving";
import { endedMessage } from "./recovery";

/** What the manager shows: settings, images, devices — with device states kept live by events. */
export function useLibrary() {
  const [overview, setOverview] = React.useState<Overview | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const toast = useToast();
  const diagnose = useDiagnosis();
  // Why each device ended last: the restart that follows says it.
  const causes = React.useRef(new Map<string, StopCause>());
  // Notices name the device; the event handlers outlive renders.
  const names = React.useRef(new Map<string, string>());
  names.current = new Map(overview?.devices.map((device) => [device.id, device.name]));

  // The answers come from the service at their own pace: an older one must not overtake a newer one or an event.
  const [reading] = React.useState(() =>
    inTurn(async () => {
      try {
        setOverview(await api.overview());
        setError(null);
      } catch (cause) {
        setError(errorMessage(cause));
      }
    }),
  );
  const refresh = reading.run;
  /** Shows what an action of the user has changed. */
  const change = React.useCallback(
    (next: React.SetStateAction<Overview | null>) => {
      reading.outdated();
      setOverview(next);
    },
    [reading],
  );

  // A refused saved state is told once per start.
  const { changed, forget } = useSaved();
  const told = React.useRef(new Set<string>());
  React.useEffect(() => {
    for (const device of overview?.devices ?? []) {
      const message = refusedStart(device);
      if (message && !told.current.has(device.id)) {
        told.current.add(device.id);
        toast(message, "error");
      }
    }
  }, [overview, toast]);
  // Loading a snapshot of a stopped device sends no event.
  React.useEffect(() => void (changed && refresh()), [changed, refresh]);

  React.useEffect(() => {
    void refresh();
    const applyState = (report: StateReport) => {
      reading.outdated();
      setOverview((current) =>
        current && {
          ...current,
          devices: current.devices.map((device) => (device.id === report.id ? { ...device, status: report } : device)),
        },
      );
    };
    const unlisten = [
      events.deviceState((report) => {
        applyState(report);
        if (report.state === "stopped") {
          told.current.delete(report.id);
          forget(report.id);
        }
        // Whether it sleeps, and what it made of a saved state, come with the list only.
        if (report.state === "stopped" || report.state === "running") void refresh();
        const name = names.current.get(report.id) ?? "The device";
        const message = endedMessage(report, name, causes.current.get(report.id));
        if (report.cause) causes.current.set(report.id, report.cause);
        if (report.state === "running") causes.current.delete(report.id);
        // A failure offers the file for a report at once.
        const failed = message && (message.error || report.restart);
        const action = failed ? { label: "Diagnostic file…", run: () => diagnose({ id: report.id, name, running: false }) } : undefined;
        if (message) toast(message.text, message.error ? "error" : undefined, action);
      }),
      // A mere confirmation belongs to the device's own window.
      events.deviceNotice((notice) => notice.tone !== "info" && toast(notice.message, "error")),
      events.devicesChanged(() => void refresh()),
      events.layersChanged(() => void refresh()),
      // Images and settings may change outside (a new image built, a folder edited): refresh on return.
      getCurrentWindow().onFocusChanged(({ payload: focused }) => {
        if (focused) void refresh();
      }),
    ];
    return () => unlisten.forEach((promise) => void promise.then((stop) => stop()));
  }, [reading, refresh, toast, diagnose, forget]);

  return { overview, error, refresh, change };
}

export type Library = ReturnType<typeof useLibrary>;
