// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api } from "@/shared/lib/ipc";
import { member } from "../device-settings/draft";
import { defaultsOf } from "../device-settings/usage";

/** Whether the device is configured with a gamepad or with sound (`devices.*`, or its profile's); `null` until known. */
export function useDeviceHas(id: string, what: "gamepad" | "sound", asked: boolean): boolean | null {
  const [has, setHas] = React.useState<boolean | null>(null);
  React.useEffect(() => {
    if (!asked) return;
    let current = true;
    Promise.all([api.getDeviceConfig(id), api.profiles()])
      .then(([view, profiles]) => {
        const given = member(view.config, `devices.${what}`) as boolean | undefined;
        if (current) setHas(given ?? defaultsOf(profiles, view.config.profile)?.[what] ?? null);
      })
      .catch(() => undefined);
    return () => {
      current = false;
      setHas(null);
    };
  }, [id, what, asked]);
  return has;
}
