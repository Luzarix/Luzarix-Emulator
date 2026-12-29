// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Button } from "@/shared/ui/button";
import { Switch } from "@/shared/ui/switch";
import { CloseStrip, StripFrame } from "../device/strip";
import type { Keymap } from "./keymap";

interface StripProps {
  app: string | null;
  /** Why the app in front is not known. */
  unknown: string | null;
  map: Keymap | null;
  broken: string | null;
  on: boolean;
  /** The device has no gamepad, so button items do nothing. */
  noGamepad: boolean;
  onSwitch: (on: boolean) => void;
  onEdit: () => void;
  onClose: () => void;
}

/** What the strip says about the app in front and its map. */
function line({ app, unknown, map, broken }: StripProps): string {
  if (!app) return unknown ?? "Looking for the app in front…";
  if (broken) return `${app} · its map cannot be read: ${broken}`;
  if (!map || map.items.length === 0) return `${app} · no key map yet`;
  return `${app} · ${map.items.length} ${map.items.length === 1 ? "item" : "items"}`;
}

/** The key map's switch, below the screen as the other strips are. */
export function KeymapStrip(props: StripProps) {
  const { app, map, on, noGamepad, onSwitch, onEdit, onClose } = props;
  const needsGamepad = noGamepad && map?.items.some((item) => item.type === "button");
  return (
    <StripFrame>
      <div className="flex items-center gap-2">
        <label className="flex min-h-8 shrink-0 cursor-pointer items-center gap-2.5 font-medium">
          <Switch checked={on} onCheckedChange={onSwitch} />
          Key map
        </label>
        <span className="min-w-0 flex-1 break-words px-1 text-[12px] text-text-2">{line(props)}</span>
        <Button size="sm" variant="secondary" disabled={!app} onClick={onEdit}>
          Edit
        </Button>
        <CloseStrip onClose={onClose} />
      </div>
      {on && <span className="text-[12px] text-text-2">Click the screen, then play. Keys of the map are not typed; Esc frees the mouse.</span>}
      {needsGamepad && <span className="text-[12px] text-warning">The device has no gamepad: its button items do nothing.</span>}
    </StripFrame>
  );
}
