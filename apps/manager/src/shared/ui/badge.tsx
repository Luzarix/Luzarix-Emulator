// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import type { Hue } from "./hue";

/** A short word about something, in the colour of its meaning. */
export function Badge({ hue = "quiet", className, ...props }: React.ComponentProps<"span"> & { hue?: Hue }) {
  return (
    <span
      data-hue={hue}
      className={cn(
        "lx-tint inline-flex h-6 items-center gap-1.5 rounded-full border border-[color-mix(in_srgb,var(--lx-hue)_30%,transparent)] px-2.5 text-[12px] font-medium whitespace-nowrap [&_svg]:size-3",
        className,
      )}
      {...props}
    />
  );
}
