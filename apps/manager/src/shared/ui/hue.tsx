// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";

/** What a colour says: the brand, a neighbour of it, or a state (`surfaces.css`). */
export type Hue = "brand" | "cyan" | "violet" | "success" | "warning" | "danger" | "quiet";

const SIZES = {
  sm: "size-7 rounded-[9px] [&_svg]:size-3.5",
  md: "size-9 rounded-[11px] [&_svg]:size-[18px]",
  lg: "size-12 rounded-[15px] [&_svg]:size-[22px]",
} as const;

/** An icon on a plate of its hue. */
export function HueIcon({ hue = "brand", size = "md", className, children }: { hue?: Hue; size?: keyof typeof SIZES; className?: string; children: React.ReactNode }) {
  return (
    <span aria-hidden data-hue={hue} className={cn("lx-tint grid shrink-0 place-items-center", SIZES[size], className)}>
      {children}
    </span>
  );
}

/** The light a card is lit by: a bloom that the caller places, stronger under the pointer (the card is `group/lit`), and
 *  the lit upper edge. Its colour is the hue of the card. */
export function CardLight({ className }: { className?: string }) {
  return (
    <>
      <span aria-hidden className={cn("lx-soft-light pointer-events-none absolute opacity-70 transition-opacity duration-180 ease-lx-soft group-hover/lit:opacity-100", className)} />
      <span aria-hidden className="lx-lit-edge" />
    </>
  );
}
