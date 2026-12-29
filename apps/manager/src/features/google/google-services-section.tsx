// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Blocks, Info, PackagePlus, RefreshCw, Trash2 } from "lucide-react";
import { api, errorMessage, events, type LayerProgress } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { Panel } from "@/shared/ui/panel";
import { Stage } from "@/shared/ui/progress";
import { useToast } from "@/shared/ui/toaster";
import type { Library } from "../devices/use-library";
import { LIMITS, googleLayer } from "./google";

const STAGES: Record<LayerProgress["stage"], string> = {
  pull: "Reading the updated apps from the device",
  read: "Unpacking the package",
  check: "Checking the apps and their permissions",
  build: "Writing the layer",
};

/** Settings: the user's Google services package — added once, then offered when a device is created. */
export function GoogleServicesSection({ library }: { library: Library }) {
  const { overview, refresh } = library;
  const toast = useToast();
  const [progress, setProgress] = React.useState<LayerProgress | null>(null);
  const [adding, setAdding] = React.useState(false);

  React.useEffect(() => {
    const stop = events.layerProgress(setProgress);
    return () => void stop.then((unlisten) => unlisten());
  }, []);
  if (!overview) return null;
  const layer = googleLayer(overview.layers);

  const add = async () => {
    const path = await api.pickPackage();
    if (!path) return;
    setAdding(true);
    setProgress(null);
    try {
      const added = await api.addLayer(path, "Google services");
      toast(`${added.name} added: ${added.packages.length} apps`);
      await refresh();
    } catch (cause) {
      toast(errorMessage(cause), "error");
    } finally {
      setAdding(false);
    }
  };

  // A running device with this layer whose Google apps may have updated themselves: the source of a refresh.
  const source = layer && overview.devices.find((device) => device.status.state === "running" && device.layers.includes(layer.id));

  const refreshFrom = async () => {
    if (!layer || !source) return;
    setAdding(true);
    setProgress(null);
    try {
      const fresh = await api.refreshLayer(layer.id, source.id);
      toast(`${fresh.name} added: new devices get the apps of ${source.name}`);
      await refresh();
    } catch (cause) {
      toast(errorMessage(cause), "error");
    } finally {
      setAdding(false);
    }
  };

  const remove = async () => {
    if (!layer) return;
    try {
      await api.deleteLayer(layer.id);
      await refresh();
    } catch (cause) {
      toast(errorMessage(cause), "error");
    }
  };

  return (
    <Panel
      icon={<Blocks />}
      title="Google services"
      description={`Bring your own package of Google apps (for example LiteGapps for ${overview.images[0] ? `Android ${overview.images[0].android}` : "your Android version"}, x86_64). Devices you create can then sign in to a Google account and install apps from Play Store.`}
      className="animate-rise"
      action={
        !layer && (
          <Button size="sm" variant="secondary" onClick={add} disabled={adding}>
            <PackagePlus /> Choose package…
          </Button>
        )
      }
    >
      {layer && (
        <div className="flex flex-col gap-3 rounded-[16px] border border-white/[0.1] bg-ink/35 px-4 py-3.5 text-[13px]">
          <div>
            <p className="font-medium break-all">{layer.source.name}</p>
            <p className="mt-0.5 text-[12px] leading-snug text-text-2">
              {`${layer.packages.length} apps · Android API ${layer.api_level || "any"} · ${layer.arch} · ${Math.round(layer.size_bytes / 1e6)} MB · used by ${layer.devices} ${layer.devices === 1 ? "device" : "devices"}`}
            </p>
          </div>
          <div className="flex flex-wrap gap-2">
            <span title={source ? `Take the Google apps ${source.name} has updated` : "Start a device that uses the package and let Play Store update Google’s apps first"}>
              <Button size="sm" variant="secondary" disabled={!source || adding} onClick={refreshFrom}>
                <RefreshCw /> Refresh from a device
              </Button>
            </span>
            <span title={layer.devices > 0 ? "Devices use it" : "Remove the package"}>
              <Button size="sm" variant="ghost" disabled={layer.devices > 0} onClick={remove}>
                <Trash2 /> Remove
              </Button>
            </span>
          </div>
        </div>
      )}
      {adding && <Stage text={progress ? `${STAGES[progress.stage]} · ${progress.percent}%` : "Starting…"} percent={progress ? progress.percent : null} />}
      <ul className="flex flex-col gap-1.5 text-[12px] leading-snug text-pretty text-text-2">
        {LIMITS.map((limit) => (
          <li key={limit} className="flex gap-2">
            <Info aria-hidden className="mt-px size-3.5 shrink-0 text-brand-300" /> {limit}
          </li>
        ))}
      </ul>
    </Panel>
  );
}
