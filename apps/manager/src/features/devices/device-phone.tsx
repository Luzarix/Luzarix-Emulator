// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { CircleAlert, Moon, Play, Power } from "lucide-react";
import type { Device } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import { startView } from "../device/boot-progress";
import { hasFailed } from "./summary";
import { wallpaperPreview } from "./wallpapers";

/** The outline of a device in the proportions of its screen, as large as fits `box`. */
export function PhoneFrame({ width, height, box, className, children }: { width: number; height: number; box: [number, number]; className?: string; children?: React.ReactNode }) {
  const scale = Math.min(box[0] / width, box[1] / height);
  const side = Math.round(width * scale);
  return (
    <span
      style={{ width: side, height: Math.round(height * scale), borderRadius: Math.round(side * 0.15) }}
      className={cn(
        "relative block shrink-0 overflow-hidden border-2 border-[color-mix(in_srgb,var(--lx-blue-300)_34%,var(--lx-ink))] bg-abyss shadow-[0_18px_34px_-16px_rgba(3,6,20,.95),0_0_0_1px_rgba(3,6,20,.9)]",
        className,
      )}
    >
      {children}
      <span className="absolute top-[2.6%] left-1/2 h-[2.4%] w-[24%] -translate-x-1/2 rounded-full bg-black/80" />
    </span>
  );
}

const RING = 2 * Math.PI * 21;

/** How far a start is, on the device's own screen. */
function BootRing({ percent }: { percent: number | null }) {
  const share = (percent ?? 0) / 100;
  return (
    <span className="relative grid size-12 place-items-center">
      <svg viewBox="0 0 48 48" className={cn("absolute inset-0 -rotate-90", percent === null && "animate-spin-slow")}>
        <circle cx="24" cy="24" r="21" fill="none" strokeWidth="3" className="stroke-white/15" />
        <circle
          cx="24"
          cy="24"
          r="21"
          fill="none"
          strokeWidth="3"
          strokeLinecap="round"
          strokeDasharray={RING}
          strokeDashoffset={RING * (1 - (percent === null ? 0.25 : Math.max(0.02, share)))}
          className="stroke-brand-300 transition-[stroke-dashoffset] duration-700 ease-linear"
        />
      </svg>
      <span className="text-[11px] font-semibold tabular-nums">{percent !== null && `${Math.round(percent)}%`}</span>
    </span>
  );
}

const PLATE = "grid size-11 place-items-center rounded-full border border-white/20 bg-ink/80 [&_svg]:size-[18px]";

/** What stands on the screen of a device that is not running. */
function Overlay({ device, failed }: { device: Device; failed: boolean }) {
  const { state } = device.status;
  if (state === "starting" || state === "booting") return <BootRing percent={startView(device).percent} />;
  if (state === "stopping") return <span className={cn(PLATE, "animate-pulse-soft text-warning")}><Power /></span>;
  if (failed) return <span className={cn(PLATE, "text-danger-text")}><CircleAlert /></span>;
  if (device.suspended) return <span className={cn(PLATE, "text-lilac")}><Moon /></span>;
  return null;
}

interface DevicePhoneProps {
  device: Device;
  disabled: boolean;
  /** Pressing it chooses the card now. */
  choosing?: boolean;
  onPress: (event: React.MouseEvent) => void;
}

/** The device's screen on its card: dark while it is off, lit while it runs. Pressing it starts or opens the device;
 *  the buttons beside it do the same for the keyboard. */
export function DevicePhone({ device, disabled, choosing, onPress }: DevicePhoneProps) {
  const { state } = device.status;
  const running = state === "running";
  const failed = hasFailed(device.status) && !device.suspended;
  const preview = wallpaperPreview(device.wallpaper);
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-hidden
      disabled={disabled}
      onClick={onPress}
      onDoubleClick={(event) => event.stopPropagation()}
      className="group/phone relative grid w-[116px] shrink-0 cursor-pointer place-items-center transition-[scale] duration-180 ease-lx active:scale-[0.98] disabled:cursor-default"
    >
      <span className={cn("lx-soft-light pointer-events-none absolute -inset-x-16 -inset-y-10 transition-opacity duration-700", running ? "opacity-100" : "opacity-0")} />
      <PhoneFrame width={device.profile.width} height={device.profile.height} box={[116, 200]}>
        {preview && (
          <img
            src={preview}
            alt=""
            draggable={false}
            className={cn(
              "size-full object-cover transition-opacity duration-700",
              running ? "opacity-100" : state === "stopped" && !device.suspended && !failed ? "opacity-45 group-hover/lit:opacity-75" : "opacity-25",
            )}
          />
        )}
        <span className="absolute inset-0 grid place-items-center">
          <Overlay device={device} failed={failed} />
        </span>
        {(state === "stopped" || running) && !disabled && !choosing && (
          <span className="absolute inset-0 grid scale-90 place-items-center opacity-0 transition-[opacity,scale] duration-180 ease-lx group-hover/phone:scale-100 group-hover/phone:opacity-100">
            <span className={cn(PLATE, "border-white/40 bg-brand-500 text-white")}>
              <Play className="translate-x-px fill-current" />
            </span>
          </span>
        )}
      </PhoneFrame>
    </button>
  );
}
