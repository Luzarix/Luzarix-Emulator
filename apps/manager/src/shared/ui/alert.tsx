// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { CircleAlert, CircleCheck, Info, TriangleAlert } from "lucide-react";
import { cn } from "@/shared/lib/cn";

const TONES = {
  info: { hue: "brand", icon: Info },
  success: { hue: "success", icon: CircleCheck },
  warning: { hue: "warning", icon: CircleAlert },
  danger: { hue: "danger", icon: TriangleAlert },
} as const;

interface AlertProps {
  tone?: keyof typeof TONES;
  title?: string;
  /** What to do about it, on the right. */
  action?: React.ReactNode;
  className?: string;
  children?: React.ReactNode;
}

/** Something the person should know now, with the way on. */
export function Alert({ tone = "info", title, action, className, children }: AlertProps) {
  const { hue, icon: Icon } = TONES[tone];
  return (
    <div
      data-hue={hue}
      role={tone === "danger" ? "alert" : "status"}
      className={cn("lx-tint flex items-start gap-3 rounded-[14px] border border-[color-mix(in_srgb,var(--lx-hue)_34%,transparent)] px-4 py-3 text-[13px] leading-snug", className)}
    >
      <Icon aria-hidden className="mt-px size-4 shrink-0" />
      <div className="min-w-0 flex-1 break-words">
        {title && <p className="font-medium">{title}</p>}
        {children && <div className={cn(title && "mt-1 text-text-2")}>{children}</div>}
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}
