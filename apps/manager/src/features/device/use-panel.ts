// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cameraIpc, type CameraState } from "./camera-ipc";
import { panel, type SoundState } from "./panel-ipc";

export interface Sound {
  /** `null` until the device told, or when it cannot (`problem`). */
  state: SoundState | null;
  problem: string | null;
  update: (state: SoundState) => void;
}

export interface CameraLink {
  /** `null` until the device told, or when it cannot (`unsupported`). */
  state: CameraState | null;
  /** Its image shows only its own picture. */
  unsupported: boolean;
  update: (state: CameraState) => void;
}

/** How a running device's picture is turned and what its sound and cameras do, live from its events. */
export function usePanel(id: string, running: boolean): { turns: number; sound: Sound; camera: CameraLink } {
  const [turns, setTurns] = React.useState(0);
  const [state, setState] = React.useState<SoundState | null>(null);
  const [problem, setProblem] = React.useState<string | null>(null);
  const [camera, setCamera] = React.useState<CameraState | null>(null);
  const [unsupported, setUnsupported] = React.useState(false);

  React.useEffect(() => {
    if (!running) return;
    let stopped = false;
    const listening = Promise.all([
      panel.display((event) => event.id === id && setTurns(event.turns)),
      panel.audio((event) => {
        if (event.id !== id) return;
        setState(event.state);
        setProblem(event.problem);
      }),
      cameraIpc.changed((event) => {
        if (event.id !== id) return;
        setCamera(event.state);
        setUnsupported(event.unsupported);
      }),
    ]);
    // Asked once the window listens: the state comes as events.
    void listening.then(() => (stopped ? undefined : panel.watch(id)));
    return () => {
      stopped = true;
      void listening.then((stops) => stops.forEach((stop) => stop()));
      setState(null);
      setProblem(null);
      setCamera(null);
      setUnsupported(false);
    };
  }, [id, running]);

  return { turns, sound: { state, problem, update: setState }, camera: { state: camera, unsupported, update: setCamera } };
}
