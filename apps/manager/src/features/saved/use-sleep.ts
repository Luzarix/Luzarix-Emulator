// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { savedIpc } from "./saved-ipc";
import { stepText } from "./saving";

/** Sleep from a device's own window, which closes when the device is off; messages go into its strip. */
export function useSleep(id: string, note: (message: string, tone?: "info" | "error") => void) {
  const [busy, setBusy] = React.useState(false);
  const [refused, setRefused] = React.useState<string | null>(null);
  const run = async () => {
    setBusy(true);
    note(stepText("suspend"), "info");
    try {
      const reason = plain((await savedIpc.suspend(id)) ?? "");
      if (reason) {
        setRefused(reason);
        note(reason, "error");
      }
    } catch (cause) {
      note(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  };
  return { blocked: refused, busy, run };
}
