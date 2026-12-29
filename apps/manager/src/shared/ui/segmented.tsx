// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { arrowChoice } from "./arrow-choice";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  hint?: string;
  icon?: React.ReactNode;
}

interface SegmentedProps<T extends string> {
  value: T;
  options: SegmentedOption<T>[];
  onChange: (value: T) => void;
  label?: string;
  className?: string;
}

/** A row of mutually exclusive choices; the lit plate slides to the chosen one. Arrow keys move the choice. */
export function Segmented<T extends string>({ value, options, onChange, label, className }: SegmentedProps<T>) {
  const chosen = options.findIndex((option) => option.value === value);
  return (
    <div
      role="radiogroup"
      aria-label={label}
      onKeyDown={arrowChoice(
        options.map((option) => option.value),
        value,
        onChange,
      )}
      className={cn("relative grid auto-cols-fr grid-flow-col gap-1 rounded-[14px] border border-white/[0.1] bg-ink/45 p-1", className)}
    >
      {chosen >= 0 && (
        <span
          aria-hidden
          style={{ width: `calc((100% - ${8 + (options.length - 1) * 4}px) / ${options.length})`, transform: `translateX(calc(${chosen} * (100% + 4px)))` }}
          className="absolute inset-y-1 left-1 rounded-[10px] bg-brand-500/45 shadow-[inset_0_0_0_1px_rgba(143,176,255,.7),inset_0_1px_0_rgba(255,255,255,.2)] transition-transform duration-180 ease-lx"
        />
      )}
      {options.map((option, index) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={index === chosen}
          tabIndex={index === Math.max(chosen, 0) ? 0 : -1}
          onClick={() => onChange(option.value)}
          className={cn(
            "relative flex min-h-9 cursor-pointer flex-col items-center justify-center rounded-[10px] px-1 py-1.5 text-center text-[13px] leading-tight transition-colors duration-180 focus-visible:shadow-glow focus-visible:outline-none",
            index === chosen ? "text-white" : "text-text-2 hover:bg-white/[0.06] hover:text-foreground",
          )}
        >
          {option.icon}
          <span className="font-medium">{option.label}</span>
          {option.hint && <span className={cn("mt-0.5 text-[11px]", index === chosen ? "text-brand-200" : "text-text-3")}>{option.hint}</span>}
        </button>
      ))}
    </div>
  );
}
