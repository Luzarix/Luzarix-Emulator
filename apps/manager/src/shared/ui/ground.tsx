// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";

/** The still ground of a window with the planet's edge at its bottom. `lit`: something runs. `high`: the planet stands
 *  higher, for a page that holds little else. `back`: the page's content reaches the planet. */
export function Ground({ lit = false, high = false, back = false, className }: { lit?: boolean; high?: boolean; back?: boolean; className?: string }) {
  return (
    <div aria-hidden className={cn("lx-ground pointer-events-none absolute inset-0 overflow-hidden", className)}>
      <div className="lx-horizon" data-back={(back && !high) || undefined}>
      <div
        key={String(high)}
        data-lit={lit || undefined}
        style={{ "--lx-rise": high ? "clamp(56px, 56vh - 268px, 400px)" : "clamp(64px, 11vh, 160px)" } as React.CSSProperties}
        className="lx-planet animate-dawn"
      >
        <span className="lx-planet-body" />
        <span className="lx-planet-rim" />
        <span className="lx-planet-flare" />
        {high && <span className="lx-planet-core" />}
      </div>
      </div>
      <div className="lx-noise absolute inset-0" />
    </div>
  );
}
