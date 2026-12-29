// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Device } from "@/shared/lib/ipc";
import { Ground } from "@/shared/ui/ground";
import { Logo } from "@/shared/ui/logo";
import { Progress } from "@/shared/ui/progress";
import { startView } from "./boot-progress";

/** What the screen area shows until the device's first frame: the start, live, stage by stage. */
export function BootScreen({ device }: { device: Device }) {
  const { percent, title } = startView(device);
  return (
    <div className="relative grid size-full place-items-center overflow-hidden bg-canvas">
      <Ground lit high />
      <div className="relative mb-[14%] flex w-[min(76%,300px)] animate-rise flex-col items-center text-center">
        <div className="relative mb-7">
          <span aria-hidden className="lx-soft-light absolute -inset-24 [--lx-light:rgba(74,120,255,.55)]" />
          <Logo className="relative size-16 rounded-[18px] shadow-[0_18px_50px_-12px_rgba(46,91,240,.9)]" />
        </div>
        <p title={device.name} className="lx-heading-fade max-w-full truncate text-[22px] leading-8 font-semibold tracking-[-0.02em]">
          {device.name}
        </p>
        <div role="status" className="mt-1 min-h-5 text-[13px] text-text-2">
          <p key={title} className="animate-fade-in">
            {title}
          </p>
        </div>
        <Progress label={title} percent={percent} className="mt-6 w-full" />
        <p className="mt-2.5 min-h-4 text-[12px] text-text-2 tabular-nums">{percent === null ? "" : `${Math.round(percent)}%`}</p>
      </div>
    </div>
  );
}
