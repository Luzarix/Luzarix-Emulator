// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";

export interface PageTab<T extends string> {
  page: T;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}

/** The pages of the manager in its title bar; the lit pill slides to the open one. */
export function PageTabs<T extends string>({ tabs, value, onChange }: { tabs: PageTab<T>[]; value: T; onChange: (page: T) => void }) {
  const chosen = tabs.findIndex((tab) => tab.page === value);
  return (
    <nav aria-label="Pages" className="relative grid auto-cols-fr grid-flow-col rounded-full border border-white/[0.1] bg-ink/45 p-1">
      <span
        aria-hidden
        style={{ width: `calc((100% - 8px) / ${tabs.length})`, transform: `translateX(${chosen * 100}%)` }}
        className="absolute inset-y-1 left-1 rounded-full bg-brand-500/45 shadow-[inset_0_0_0_1px_rgba(143,176,255,.6),inset_0_1px_0_rgba(255,255,255,.2),0_0_22px_-6px_rgba(91,140,255,.9)] transition-transform duration-180 ease-lx"
      />
      {tabs.map(({ page, label, icon: Icon }) => (
        <button
          key={page}
          type="button"
          aria-current={page === value ? "page" : undefined}
          onClick={() => onChange(page)}
          className={cn(
            "relative flex h-8 min-w-28 cursor-pointer items-center justify-center gap-2 rounded-full px-4 text-[13px] font-medium transition-colors duration-180 focus-visible:shadow-glow focus-visible:outline-none",
            page === value ? "text-white" : "text-text-2 hover:text-foreground",
          )}
        >
          <Icon className={cn("size-4 transition-colors", page === value && "text-brand-200")} />
          {label}
        </button>
      ))}
    </nav>
  );
}
