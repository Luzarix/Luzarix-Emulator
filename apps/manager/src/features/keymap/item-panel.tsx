// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Trash2 } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { Select } from "@/shared/ui/field";
import { Slider, StripButton } from "../device/strip";
import { BUTTON_NAMES } from "../device/gamepad";
import { keySlots, TYPES } from "./edit";
import { keyLabel, type Item } from "./keymap";

const MOUSE = ["MouseLeft", "MouseMiddle", "MouseRight"];

/** Waits for the next key, or a mouse button pressed on the box itself. Escape ends the wait. */
function KeyWait({ onKey, onCancel }: { onKey: (code: string) => void; onCancel: () => void }) {
  React.useEffect(() => {
    const down = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.code === "Escape") onCancel();
      else if (event.code) onKey(event.code);
    };
    window.addEventListener("keydown", down, true);
    return () => window.removeEventListener("keydown", down, true);
  }, [onKey, onCancel]);
  return (
    <div
      onPointerDown={(event) => onKey(MOUSE[event.button] ?? "MouseLeft")}
      onContextMenu={(event) => event.preventDefault()}
      className="cursor-crosshair rounded-[12px] border-2 border-dashed border-brand-300/70 bg-brand-500/15 px-3 py-3 text-center text-[13px]"
    >
      Press a key, or click here with a mouse button. Esc cancels.
    </div>
  );
}

interface PanelProps {
  item: Item;
  /** The member waiting for its key. */
  waiting: string | null;
  onWait: (member: string | null) => void;
  onKey: (member: string, code: string) => void;
  onChange: (item: Item) => void;
  onDelete: () => void;
}

/** The settings of the chosen item. */
export function ItemPanel({ item, waiting, onWait, onKey, onChange, onDelete }: PanelProps) {
  const cancel = React.useCallback(() => onWait(null), [onWait]);
  const got = React.useCallback((code: string) => waiting && onKey(waiting, code), [waiting, onKey]);
  const slider = (label: string, value: number, lowest: number, highest: number, step: number, set: (next: number) => void) => (
    <label className="flex items-center gap-2">
      <span className="w-14 shrink-0 text-text-2">{label}</span>
      <Slider min={lowest} max={highest} step={step} value={value} onChange={(event) => set(Number(event.target.value))} />
      <span className="w-10 text-right text-text-2 tabular-nums">{value}</span>
    </label>
  );
  return (
    <div className="flex flex-col gap-2 rounded-[14px] border border-white/[0.1] bg-ink/35 px-3 py-2.5 text-[13px]">
      <div className="flex items-center gap-2">
        <span className="font-semibold">{TYPES.find((entry) => entry.type === item.type)?.label}</span>
        <span className="min-w-0 flex-1 text-[12px] leading-snug text-text-2">{TYPES.find((entry) => entry.type === item.type)?.hint}</span>
        <StripButton label="Delete the item" className="-mr-1 hover:bg-danger/15 hover:text-danger-text" onClick={onDelete}>
          <Trash2 />
        </StripButton>
      </div>
      <div className="flex flex-wrap gap-1.5">
        {keySlots(item).map((slot) => (
          <Button key={slot.member} size="sm" variant={waiting === slot.member ? "primary" : "secondary"} onClick={() => onWait(slot.member)}>
            {slot.label}: {slot.key ? keyLabel(slot.key) : "press to set"}
          </Button>
        ))}
      </div>
      {waiting && <KeyWait onKey={got} onCancel={cancel} />}
      {item.type === "stick" && slider("Radius", item.radius, 0.05, 0.4, 0.01, (radius) => onChange({ ...item, radius }))}
      {item.type === "look" && slider("Speed", item.speed, 0.2, 5, 0.1, (speed) => onChange({ ...item, speed }))}
      {item.type === "swipe" && slider("Time, ms", item.ms, 50, 1000, 10, (ms) => onChange({ ...item, ms }))}
      {item.type === "button" && (
        <Select aria-label="Gamepad button" className="h-9 text-[13px]" value={item.button} onChange={(event) => onChange({ ...item, button: event.target.value })}>
          {BUTTON_NAMES.map((name) => (
            <option key={name} value={name}>
              {name.replace("BTN_", "")}
            </option>
          ))}
        </Select>
      )}
    </div>
  );
}
