// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { BadgeCheck, FileArchive, FolderOpen, History, Moon, MoreHorizontal, Pencil, RotateCcw, Settings2, SquareCheck, Trash2 } from "lucide-react";
import { api, errorMessage } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/shared/ui/menu";
import { useToast } from "@/shared/ui/toaster";
import { useDiagnosis } from "../diagnosis/diagnosis-provider";
import { useSaved } from "../saved/saved-provider";
import type { DeviceCardProps } from "./device-card";

/** What else can be done with a device, behind the card's "More". */
export function CardMenu(props: DeviceCardProps) {
  const { device, devicesDir, onRename, onSettings, onDelete, google, onRegister, onChoose } = props;
  const toast = useToast();
  const diagnose = useDiagnosis();
  const { jobs } = useSaved();
  const state = device.status.state;
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="icon-sm" variant="ghost" aria-label="More" className="-mr-1.5">
          <MoreHorizontal />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        <SavedItems device={device} />
        <MenuItem onSelect={() => onSettings(device)}>
          <Settings2 /> Settings
        </MenuItem>
        <MenuItem onSelect={() => onRename(device)}>
          <Pencil /> Rename
        </MenuItem>
        {onChoose && (
          <MenuItem onSelect={() => onChoose(device.id, false)}>
            <SquareCheck /> {props.selected ? "Do not select" : "Select"}
          </MenuItem>
        )}
        <MenuItem onSelect={() => api.openFolder(`${devicesDir}\\${device.id}`).catch((cause) => toast(errorMessage(cause), "error"))}>
          <FolderOpen /> Open folder
        </MenuItem>
        <MenuItem onSelect={() => diagnose({ id: device.id, name: device.name, running: state === "running" })}>
          <FileArchive /> Diagnostic file…
        </MenuItem>
        {google && onRegister && (
          <MenuItem disabled={state !== "running"} onSelect={() => onRegister(device)}>
            <BadgeCheck /> Google registration
          </MenuItem>
        )}
        <MenuSeparator />
        <MenuItem danger disabled={state !== "stopped" || jobs.has(device.id)} onSelect={() => onDelete(device)}>
          <Trash2 /> Delete
        </MenuItem>
      </MenuContent>
    </Menu>
  );
}

/** Sleep, the start that drops a saved state, and the snapshots (ADR 0040). */
function SavedItems({ device }: Pick<DeviceCardProps, "device">) {
  const { jobs, refusals, sleep, openSnapshots, coldStart } = useSaved();
  const state = device.status.state;
  const busy = jobs.has(device.id);
  const blocked = refusals.get(device.id) ?? null;
  return (
    <>
      {state === "running" && (
        <>
          <MenuItem disabled={busy || blocked !== null} onSelect={() => sleep(device)}>
            <Moon /> Sleep
          </MenuItem>
          {blocked && <p className="px-2.5 pb-1.5 text-[12px] leading-snug text-text-3">{blocked}</p>}
        </>
      )}
      {state === "stopped" && device.suspended && (
        <MenuItem disabled={busy || !device.image_found} onSelect={() => coldStart(device)}>
          <RotateCcw /> Start from scratch
        </MenuItem>
      )}
      <MenuItem onSelect={() => openSnapshots({ id: device.id, name: device.name, running: state !== "stopped" })}>
        <History /> Snapshots…
      </MenuItem>
    </>
  );
}
