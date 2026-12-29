// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { HueIcon, type Hue } from "./hue";

interface PanelProps {
  icon?: React.ReactNode;
  hue?: Hue;
  title: string;
  description?: React.ReactNode;
  /** At the right of the title: the one thing to do here. */
  action?: React.ReactNode;
  className?: string;
  children?: React.ReactNode;
}

/** A raised card about one subject, with its name and what it is for. */
export function Panel({ icon, hue = "brand", title, description, action, className, children }: PanelProps) {
  return (
    <section data-hue={hue} aria-label={title} className={cn("lx-panel relative flex flex-col gap-5 rounded-[22px] p-6", className)}>
      <span aria-hidden className="lx-lit-edge opacity-60" />
      <div className="relative flex flex-col gap-2.5">
        <div className="flex items-center gap-3.5">
          {icon && <HueIcon hue={hue}>{icon}</HueIcon>}
          <h2 className="min-w-0 flex-1 text-[16px] leading-6 font-semibold tracking-[-0.01em]">{title}</h2>
          {action && <div className="shrink-0">{action}</div>}
        </div>
        {description && <p className="max-w-[640px] text-[13px] leading-relaxed text-text-2">{description}</p>}
      </div>
      {children}
    </section>
  );
}

/** A list of things inside a panel: one frame, a line between two rows. */
export function Rows({ className, ...props }: React.ComponentProps<"ul">) {
  return <ul className={cn("relative divide-y divide-white/[0.08] rounded-[16px] border border-white/[0.1] bg-ink/35", className)} {...props} />;
}
