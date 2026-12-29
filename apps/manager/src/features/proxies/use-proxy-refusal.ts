// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { useToast } from "@/shared/ui/toaster";
import { useProxies } from "./proxies-provider";
import { proxyRefusal } from "./refusal";

/** Tells a start refused because of the device's proxy, with the way to the list; `false`: it had another reason. */
export function useProxyRefusal(): (cause: unknown, device: string) => boolean {
  const { open } = useProxies();
  const toast = useToast();
  return React.useCallback(
    (cause, device) => {
      const said = proxyRefusal(cause);
      if (said) toast(`${device}: ${said}`, "error", { label: "Open Proxies", run: () => open() });
      return said !== null;
    },
    [open, toast],
  );
}
