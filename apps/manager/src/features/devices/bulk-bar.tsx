// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Moon, Play, Power, Trash2, X } from "lucide-react";
import type { Device } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { Progress } from "@/shared/ui/progress";
import { useSaved } from "../saved/saved-provider";
import { canTake, DOING, NONE_TAKES, type BulkAction } from "./bulk";
import type { BulkWork } from "./use-bulk";

const ACTIONS: { action: BulkAction; label: string; icon: React.ReactNode }[] = [
  { action: "start", label: "Start", icon: <Play className="fill-current" /> },
  { action: "sleep", label: "Sleep", icon: <Moon /> },
  { action: "stop", label: "Turn off", icon: <Power /> },
  { action: "delete", label: "Delete…", icon: <Trash2 /> },
];

interface BulkBarProps {
  /** Those chosen, in the order of the page. */
  devices: readonly Device[];
  /** How many devices the page shows. */
  shown: number;
  work: BulkWork | null;
  onAction: (action: BulkAction, devices: Device[]) => void;
  onStop: () => void;
  onAll: () => void;
  onClear: () => void;
}

/** What can be done with the chosen devices together; while it is done, how far it is. */
export function BulkBar({ devices, shown, work, onAction, onStop, onAll, onClear }: BulkBarProps) {
  const { jobs } = useSaved();
  // Messages stand above the bar.
  React.useEffect(() => {
    document.documentElement.style.setProperty("--lx-lift", "68px");
    return () => void document.documentElement.style.removeProperty("--lx-lift");
  }, []);
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-5 z-30 flex justify-center">
      <div role="toolbar" aria-label="Chosen devices" className="lx-float pointer-events-auto flex h-[52px] animate-pop items-center gap-1.5 rounded-full pr-2.5 pl-5 text-[13px]">
        {work ? (
          <>
            <span role="status" className="font-medium tabular-nums">
              {DOING[work.action]} {work.at} of {work.of}
            </span>
            <Progress label={DOING[work.action]} percent={((work.at - 1) / work.of) * 100} className="mx-2.5 w-32" />
            <Button size="sm" variant="secondary" onClick={onStop}>
              Cancel
            </Button>
          </>
        ) : (
          <>
            <span role="status" className="font-medium whitespace-nowrap tabular-nums">
              {devices.length} selected
            </span>
            <Button size="sm" variant="ghost" disabled={devices.length === shown} onClick={onAll} className="mr-1 px-3">
              Select all {shown}
            </Button>
            {ACTIONS.map(({ action, label, icon }) => {
              const takers = devices.filter((device) => canTake(action, device, jobs.has(device.id)));
              return (
                // The hint is on the outside: a button that is off tells nothing.
                <span key={action} title={takers.length === 0 ? NONE_TAKES[action] : takers.length < devices.length ? `${takers.length} of the ${devices.length} selected` : undefined}>
                  <Button size="sm" variant={action === "delete" ? "destructive" : "secondary"} disabled={takers.length === 0} onClick={() => onAction(action, takers)}>
                    {icon} {label}
                    {takers.length > 0 && takers.length < devices.length && <span className="-ml-0.5 tabular-nums opacity-70">{takers.length}</span>}
                  </Button>
                </span>
              );
            })}
            <Button size="icon-sm" variant="ghost" aria-label="Clear the selection" title="Clear the selection" onClick={onClear} className="ml-0.5">
              <X />
            </Button>
          </>
        )}
      </div>
    </div>
  );
}
