// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { CheckBox, ChoiceCards } from "@/shared/ui/choice-cards";
import { LEVELS } from "./access";
import type { Rights } from "./access-ipc";

export interface NamedDevice {
  id: string;
  name: string;
}

interface Props {
  devices: NamedDevice[];
  rights: Rights;
  chosen: string[];
  onRights: (rights: Rights) => void;
  onChosen: (chosen: string[]) => void;
}

/** What a new token may do and with which devices. Both stay as chosen for the token's life. */
export function TokenRights({ devices, rights, chosen, onRights, onChosen }: Props) {
  const toggle = (id: string, on: boolean) => onChosen(on ? [...chosen, id] : chosen.filter((held) => held !== id));
  const levels = LEVELS.map(({ value, label, text }) => ({ value, title: label, text }));
  return (
    <>
      <ChoiceCards label="What it may do" value={rights} options={levels} onChange={onRights} />
      {devices.length > 0 && (
        <fieldset className="min-w-0 text-[13px]" disabled={rights === "manage"}>
          <legend className="font-medium">Devices</legend>
          <p className="mt-1 text-[12px] text-text-2">{rights === "manage" ? "Manage is always for every device." : "None chosen: every device, also those made later."}</p>
          {rights !== "manage" && (
            <div className="mt-2 flex max-h-[148px] flex-col overflow-y-auto rounded-[14px] border border-white/[0.1] bg-ink/35 p-1.5">
              {devices.map((device) => (
                <label key={device.id} className="flex min-h-8 cursor-pointer items-center gap-2.5 rounded-[9px] px-2 hover:bg-white/[0.06]">
                  <CheckBox checked={chosen.includes(device.id)} onChange={(event) => toggle(device.id, event.target.checked)} />
                  <span title={device.name} className="truncate">{device.name}</span>
                </label>
              ))}
            </div>
          )}
        </fieldset>
      )}
    </>
  );
}
