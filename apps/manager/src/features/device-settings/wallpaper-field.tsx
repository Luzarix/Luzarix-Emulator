// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { PhoneFrame } from "../devices/device-phone";
import { WALLPAPERS } from "../devices/wallpapers";
import { Group } from "./group";

interface WallpaperProps {
  /** Empty: the image's own. */
  value: string;
  offered: string[];
  onChange: (value: string) => void;
}

/** The wallpapers of the image as they look on a phone. */
export function WallpaperField({ value, offered, onChange }: WallpaperProps) {
  const name = React.useId();
  return (
    <Group label="Wallpaper">
      <div role="radiogroup" aria-label="Wallpaper" className="grid grid-cols-[repeat(auto-fill,minmax(104px,1fr))] gap-2">
        {["", ...offered].map((variant) => {
          const known = WALLPAPERS[variant];
          return (
            <label
              key={variant}
              className={cn(
                "flex cursor-pointer flex-col items-center gap-2 rounded-[16px] border border-transparent px-2 pt-3 pb-2 text-center text-[12px] text-text-2 transition-[border-color,background-color] duration-180",
                "hover:bg-white/[0.05] has-checked:border-brand-300/75 has-checked:bg-brand-500/20 has-checked:text-foreground has-focus-visible:shadow-glow",
              )}
            >
              <input type="radio" name={name} className="sr-only" checked={value === variant} onChange={() => onChange(variant)} />
              <PhoneFrame width={1080} height={2160} box={[72, 144]}>
                {known ? <img src={known.preview} alt="" draggable={false} className="size-full object-cover" /> : <span className="absolute inset-0 bg-[linear-gradient(180deg,var(--lx-surface-3),var(--lx-ink))]" />}
              </PhoneFrame>
              <span className="w-full break-words">{variant === "" ? "Default" : (known?.title ?? variant)}</span>
            </label>
          );
        })}
      </div>
    </Group>
  );
}
