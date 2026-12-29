// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, type HostLimits } from "@/shared/lib/ipc";
import { Gauge } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { Panel } from "@/shared/ui/panel";
import { useToast } from "@/shared/ui/toaster";
import { BOUND_WORDS, hostLine, profileName, sizeOf } from "./limits";

/** How many devices this computer runs (`host.check` `limits`, ADR 0046); hidden with a service that does not say. */
export function LimitsCard() {
  const [limits, setLimits] = React.useState<HostLimits | null>(null);
  const [busy, setBusy] = React.useState(false);
  const toast = useToast();
  React.useEffect(() => {
    api.hostCheck().then((check) => setLimits(check.limits ?? null)).catch(() => setLimits(null));
  }, []);
  if (!limits) return null;

  const again = async () => {
    setBusy(true);
    try {
      setLimits((await api.hostCheck(true)).limits ?? null);
    } catch (cause) {
      toast(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Panel
      icon={<Gauge />}
      hue="cyan"
      title="How many devices this computer runs"
      description={hostLine(limits)}
      className="animate-rise"
      action={
        <Button size="sm" variant="secondary" onClick={again} disabled={busy}>
          {busy ? "Checking…" : "Check again"}
        </Button>
      }
    >
      <table className="w-full text-left text-[13px]">
        <thead>
          <tr className="text-[12px] text-text-2">
            <th className="pr-3 pb-2 font-medium">Profile</th>
            <th className="pr-3 pb-2 font-medium">Each device gets</th>
            <th className="pr-3 pb-2 font-medium">At once</th>
            <th className="pr-3 pb-2 font-medium">Limited by</th>
          </tr>
        </thead>
        <tbody>
          {limits.profiles.map((row) => (
            <tr key={row.profile} className="border-t border-white/[0.08]">
              <td className="py-2 pr-3 font-medium">{profileName(row.profile)}</td>
              <td className="py-2 pr-3 text-text-2 tabular-nums">{sizeOf(row)}</td>
              <td className="py-2 pr-3 text-[15px] font-semibold tabular-nums">{row.fits_at_once}</td>
              <td className="py-2 pr-3 text-text-2">{BOUND_WORDS[row.bound_by]}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="text-[12px] leading-snug text-text-3">An estimate: starting more is allowed, the computer just gets slow.</p>
    </Panel>
  );
}
