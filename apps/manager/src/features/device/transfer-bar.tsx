// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { CircleAlert, CircleCheck, Download } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { plain } from "@/shared/lib/words";
import { Button } from "@/shared/ui/button";
import { Progress } from "@/shared/ui/progress";
import { hoverLabel } from "./drop-plan";
import { StripFrame } from "./strip";
import type { Active, Note } from "./use-transfers";

/**
 * The strip at the lower edge of the device window: what a drop will do, the running transfer with Cancel, how the
 * last ones ended, and every other message of the window. It takes room of its own (the screen surface lies above the web view and would cover an overlay) and
 * is not there when there is nothing to say.
 */
export function TransferBar({
  hovering,
  active,
  notes,
  onCancel,
}: {
  hovering: string[] | null;
  active: Active | null;
  notes: Note[];
  onCancel: () => void;
}) {
  if (!hovering && !active && !notes.length) return null;
  return (
    <StripFrame className="py-2.5 pr-3.5">
      {hovering && (
        <p className="flex items-center gap-2 font-medium text-brand-200">
          <Download className="size-4 shrink-0" />
          {hoverLabel(hovering)}
        </p>
      )}
      {active && (
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center gap-2">
            <span className="min-w-0 flex-1 truncate">
              {label(active)}
              {active.waiting > 0 && <span className="text-text-2"> · {active.waiting} more</span>}
            </span>
            <Button size="sm" variant="ghost" className="-my-1 -mr-2" onClick={onCancel}>
              Cancel
            </Button>
          </div>
          <Progress label={label(active)} percent={active.kind === "install" && active.percent >= 100 ? null : active.percent} />
        </div>
      )}
      {notes.map((note) => (
        <p key={note.id} role={note.tone === "error" ? "alert" : "status"} className={cn("flex animate-rise items-start gap-2", note.tone === "error" && "text-danger-text")}>
          {note.tone === "error" ? <CircleAlert className="mt-px size-4 shrink-0" /> : <CircleCheck className="mt-px size-4 shrink-0 text-success" />}
          <span className="min-w-0 break-words">{plain(note.message)}</span>
        </p>
      ))}
    </StripFrame>
  );
}

function label(active: Active): string {
  if (active.kind === "copy") return `Copying ${active.name} · ${active.percent}%`;
  // At 100 % everything is on the device and Android does the installation.
  return active.percent < 100 ? `Sending ${active.name} · ${active.percent}%` : `Installing ${active.name}…`;
}
