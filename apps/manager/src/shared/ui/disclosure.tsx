// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { ChevronDown } from "lucide-react";
import { cn } from "@/shared/lib/cn";

/** What is rarely needed, folded away under a line that says what it is set to now. */
export function Disclosure({ label, summary, children }: { label: string; summary?: string; children: React.ReactNode }) {
  const [open, setOpen] = React.useState(false);
  const id = React.useId();
  return (
    <section className="rounded-[16px] border border-white/[0.1] bg-white/[0.03]">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(!open)}
        className="flex min-h-12 w-full cursor-pointer items-center gap-3 rounded-[16px] px-4 py-2.5 text-left text-[13px] transition-colors hover:bg-white/[0.05] focus-visible:shadow-glow focus-visible:outline-none"
      >
        <span className="shrink-0 font-medium">{label}</span>
        <span className="min-w-0 flex-1 truncate text-right text-[12px] text-text-2">{!open && summary}</span>
        <ChevronDown aria-hidden className={cn("size-4 shrink-0 text-text-2 transition-[rotate] duration-180 ease-lx", open && "rotate-180")} />
      </button>
      {open && (
        <div id={id} className="flex animate-fade-in flex-col gap-5 px-4 pt-2 pb-5">
          {children}
        </div>
      )}
    </section>
  );
}
