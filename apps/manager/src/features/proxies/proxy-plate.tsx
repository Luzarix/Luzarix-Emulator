// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Globe, KeyRound, LoaderCircle, TriangleAlert } from "lucide-react";
import { Flag } from "@/shared/ui/flag";
import { HueIcon, type Hue } from "@/shared/ui/hue";
import type { Proxy } from "./proxies-ipc";
import { stateOf, type ProxyState } from "./proxy-view";

const HUES: Record<ProxyState, Hue> = { working: "success", failed: "danger", problem: "warning", unchecked: "quiet" };
const ICONS = { working: Globe, failed: TriangleAlert, problem: KeyRound, unchecked: Globe };

/** A proxy at a glance: the flag of the country it comes out in, or what keeps it from working, in the colour of that. */
export function ProxyPlate({ proxy, busy, size }: { proxy: Proxy; busy?: boolean; size?: "sm" | "md" }) {
  const state = stateOf(proxy);
  const Icon = ICONS[state];
  const country = state === "working" && proxy.last_check?.country;
  return (
    <HueIcon hue={busy ? "brand" : country ? "quiet" : HUES[state]} size={size}>
      {busy ? <LoaderCircle className="animate-spin" /> : country ? <Flag country={country} className={size === "sm" ? "text-[17px]" : "text-[22px]"} /> : <Icon />}
    </HueIcon>
  );
}
