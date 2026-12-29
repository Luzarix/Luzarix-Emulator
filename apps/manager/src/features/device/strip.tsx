// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { X } from "lucide-react";
import { cn } from "@/shared/lib/cn";

/** Controls below the screen of a device window: the screen's native surface would cover a panel that floats. */
export function StripFrame({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      className={cn("flex shrink-0 animate-fade-in flex-col gap-2 border-t border-white/[0.1] bg-[linear-gradient(180deg,var(--lx-surface-2),var(--lx-surface-1))] py-2 pr-2 pl-3.5 text-[13px] leading-snug", className)}
      {...props}
    />
  );
}

/** A small button of a strip, by its icon alone. */
export function StripButton({ label, className, ...props }: React.ComponentProps<"button"> & { label: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cn(
        "grid size-8 shrink-0 cursor-pointer place-items-center rounded-[10px] text-text-2 transition-colors duration-150 hover:bg-white/[0.09] hover:text-foreground focus-visible:shadow-glow focus-visible:outline-none [&_svg]:size-4",
        className,
      )}
      {...props}
    />
  );
}

export function CloseStrip({ onClose }: { onClose: () => void }) {
  return (
    <StripButton label="Close" onClick={onClose}>
      <X />
    </StripButton>
  );
}

interface SliderProps extends Omit<React.ComponentProps<"input">, "type" | "value" | "min" | "max"> {
  value: number;
  min: number;
  max: number;
}

/** A slider whose track is lit up to the handle. */
export function Slider({ value, min, max, className, ...props }: SliderProps) {
  const share = { "--lx-share": `${((value - min) / (max - min)) * 100}%` } as React.CSSProperties;
  return <input type="range" min={min} max={max} value={value} style={share} className={cn("lx-slider min-w-0 flex-1", className)} {...props} />;
}
