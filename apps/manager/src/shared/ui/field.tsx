// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { ChevronDown } from "lucide-react";
import { cn } from "@/shared/lib/cn";

const control = [
  "h-10 w-full rounded-[12px] border border-control bg-ink/60 px-3.5 text-sm text-foreground transition-[border-color,box-shadow,background-color] duration-180 ease-lx",
  "placeholder:text-text-3 hover:border-brand-300/70 focus:border-brand-400 focus:bg-ink/80 focus:shadow-glow focus:outline-none",
];

/** A labelled control with an optional hint under it. */
export function Field({ label, hint, children, className }: { label: string; hint?: string; children: React.ReactNode; className?: string }) {
  return (
    <label className={cn("flex min-w-0 flex-col gap-2", className)}>
      <span className="text-[13px] font-medium">{label}</span>
      {children}
      {hint && <span className="text-[12px] leading-snug text-text-3">{hint}</span>}
    </label>
  );
}

export function Input({ className, ...props }: React.ComponentProps<"input">) {
  return <input className={cn(control, className)} spellCheck={false} {...props} />;
}

export function TextArea({ className, ...props }: React.ComponentProps<"textarea">) {
  return <textarea className={cn(control, "h-auto min-h-[68px] resize-y py-2.5", className)} spellCheck={false} {...props} />;
}

/** Escape in the open list closes the list alone. A dialog around it listens at the document and would close with it:
 *  the key is kept from it, and the web view does the rest. */
function useOwnEscape() {
  const list = React.useRef<HTMLSelectElement>(null);
  React.useEffect(() => {
    if (!CSS.supports("selector(:open)")) return;
    const keep = (event: KeyboardEvent) => {
      if (event.key === "Escape" && list.current?.matches(":open")) event.stopPropagation();
    };
    window.addEventListener("keydown", keep, true);
    return () => window.removeEventListener("keydown", keep, true);
  }, []);
  return list;
}

/** A native select; disabled (one choice only) it reads as plain text: no arrow, no hover. */
export function Select({ className, children, disabled, ...props }: React.ComponentProps<"select">) {
  const list = useOwnEscape();
  return (
    <div className="relative">
      <select
        ref={list}
        disabled={disabled}
        className={cn(
          control,
          "lx-select cursor-pointer items-center pr-9",
          disabled && "cursor-default border-white/[0.08] bg-white/[0.03] text-text-2 opacity-100 hover:border-white/[0.08]",
          className,
        )}
        {...props}
      >
        {children}
      </select>
      {!disabled && <ChevronDown aria-hidden className="pointer-events-none absolute top-1/2 right-3 size-4 -translate-y-1/2 text-text-2" />}
    </div>
  );
}
