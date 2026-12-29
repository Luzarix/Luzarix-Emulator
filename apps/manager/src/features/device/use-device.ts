// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { lacksAgent } from "../images/own-system";
import { api, errorMessage, events, type Device, type ScreenStats, type StateReport } from "@/shared/lib/ipc";

/** The device of a device window: its record, live state and the screen's statistics. */
export function useDevice(id: string) {
  const [device, setDevice] = React.useState<Device | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  // Whether the image has the agent: known with the images.
  const [agent, setAgent] = React.useState(true);
  const [stats, setStats] = React.useState<ScreenStats | null>(null);

  React.useEffect(() => {
    api
      .overview()
      .then((overview) => {
        const found = overview.devices.find((item) => item.id === id) ?? null;
        setDevice(found);
        setAgent(!lacksAgent(overview.images.find((item) => item.id === found?.image)));
        if (!found) setError("No such device");
      })
      .catch((cause) => setError(errorMessage(cause)));
    const apply = (report: StateReport) => {
      if (report.id !== id) return;
      setDevice((current) => current && { ...current, status: report });
      if (report.state !== "running") setStats(null);
    };
    // Screen statistics are sent to this window only.
    const window = getCurrentWebviewWindow();
    const unlisten = [
      events.deviceState(apply),
      window.listen<ScreenStats>("screen-stats", (event) => setStats(event.payload)),
    ];
    return () => unlisten.forEach((promise) => void promise.then((stop) => stop()));
  }, [id]);

  return { device, error, stats, agent };
}
