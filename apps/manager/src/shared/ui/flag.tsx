// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { cn } from "@/shared/lib/cn";

/** The letter "A" as half of a flag. */
const FIRST_HALF = 0x1f1e6;

/** The flag of a country (`GB`), from the window's own font of flags: Windows has none. */
export function Flag({ country, className }: { country: string; className?: string }) {
  const halves = [...country.toUpperCase()].map((letter) => FIRST_HALF + letter.charCodeAt(0) - 65);
  return (
    <span aria-hidden className={cn("font-flags leading-none font-normal tracking-normal", className)}>
      {String.fromCodePoint(...halves)}
    </span>
  );
}
