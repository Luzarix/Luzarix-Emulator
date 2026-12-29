// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { useFrontApp } from "./use-front-app";
import { useMachine, useMapOf } from "./use-keymap";

/** Everything the device window keeps about key maps: the switch, the app in front, its map and the editor. */
export function useKeymapPanel(options: {
  id: string;
  running: boolean;
  /** The key map strip is open: the app in front is followed. */
  open: boolean;
  aspect: number;
  mapped: React.RefObject<readonly string[]>;
  onError: (message: string) => void;
}) {
  const { id, running, open, aspect, mapped, onError } = options;
  const [on, setOn] = React.useState(false);
  const [editing, setEditing] = React.useState<string | null>(null);
  const front = useFrontApp(id, running && (on || open) && editing === null);
  const kept = useMapOf(editing ?? front.app);
  React.useEffect(() => {
    if (running) return;
    setOn(false);
    setEditing(null);
  }, [running]);
  const active = on && running && editing === null ? kept.map : null;
  useMachine(id, active, aspect, mapped, onError);
  const closeEditor = React.useCallback(
    (saved: boolean) => {
      setEditing(null);
      if (saved) kept.reload();
    },
    [kept.reload],
  );
  return {
    on,
    setOn,
    front,
    kept,
    editing,
    edit: () => setEditing(front.app),
    closeEditor,
    /** The map in use has gamepad buttons, so the gamepad is sent even without a pad. */
    buttons: active?.items.some((item) => item.type === "button") ?? false,
  };
}
