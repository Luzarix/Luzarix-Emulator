// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Zap } from "lucide-react";
import type { Image } from "@/shared/lib/ipc";
import { bytes, date } from "@/shared/lib/format";
import { Button } from "@/shared/ui/button";
import { Stage } from "@/shared/ui/progress";
import { lacksAgent, NO_COPIES } from "./own-system";
import { preparedView, progressView } from "./prepare-state";
import type { PrepareControl } from "./use-prepare";

/** The prepared disk of an image (ADR 0029): the offer to make it, its making, or what is kept. */
export function PreparedRow({ image, supported, control }: { image: Image; supported: boolean; control: PrepareControl }) {
  const preparing = control.states[image.id];
  const view = preparedView(supported, image.prepared !== undefined, preparing);
  if (lacksAgent(image)) return <p className="relative border-t border-white/[0.08] bg-ink/25 px-5 py-3 text-[12px] text-text-2">{NO_COPIES}</p>;
  if (view === "hidden") return null;
  return (
    <div className="relative flex min-h-14 items-center gap-4 border-t border-white/[0.08] bg-ink/25 px-5 py-3 text-[12px]">
      {view === "offer" && (
        <>
          <p className="min-w-0 flex-1 leading-snug text-text-2">
            Takes a few minutes and disk space, and keeps the computer busy. Closing the Manager stops it.
          </p>
          <Button size="sm" variant="secondary" onClick={() => void control.prepare(image.id, false)}>
            <Zap /> Prepare for fast start
          </Button>
        </>
      )}
      {view === "running" && <Running image={image.id} control={control} />}
      {view === "ready" && image.prepared && (
        <>
          <p className="flex min-w-0 flex-1 items-center gap-2 text-success tabular-nums">
            <Zap aria-hidden className="size-3.5 shrink-0" /> Prepared {date(image.prepared.prepared_at_ms)} · {bytes(image.prepared.size_bytes)}
          </p>
          <Button size="sm" variant="ghost" onClick={() => void control.prepare(image.id, true)}>
            Prepare again
          </Button>
          <Button size="sm" variant="ghost" onClick={() => void control.remove(image.id)}>
            Delete prepared disk
          </Button>
        </>
      )}
    </div>
  );
}

function Running({ image, control }: { image: string; control: PrepareControl }) {
  const { text, percent } = progressView(control.states[image]?.progress ?? null);
  return (
    <>
      <Stage text={text} percent={percent} className="min-w-0 flex-1 gap-1.5 text-[length:inherit]" />
      <Button size="sm" variant="secondary" onClick={() => void control.cancel(image)}>
        Cancel
      </Button>
    </>
  );
}
