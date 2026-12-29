// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { arrowChoice } from "./arrow-choice";
import type { Hue } from "./hue";
import { Lamp } from "./status";

export interface FilterOption<T extends string> {
  value: T;
  label: string;
  count: number;
  /** The lamp of the state; none for all of them. */
  hue?: Hue;
  /** In place of the lamp. */
  icon?: React.ReactNode;
  title?: string;
}

interface FilterLineProps<T extends string> {
  label: string;
  value: T;
  options: FilterOption<T>[];
  onChange: (value: T) => void;
}

/** The line under a page's name when there is much to see: how many are in each state, and pressed, only those. */
export function FilterLine<T extends string>({ label, value, options, onChange }: FilterLineProps<T>) {
  const values = options.map((option) => option.value);
  return (
    <div role="radiogroup" aria-label={label} onKeyDown={arrowChoice(values, value, onChange)} className="flex max-w-full flex-none flex-wrap items-center gap-1">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          tabIndex={option.value === value ? 0 : -1}
          title={option.title}
          onClick={() => onChange(option.value)}
          className={cn(
            "flex h-8 cursor-pointer items-center gap-2 rounded-full border px-3 text-[13px] whitespace-nowrap transition-colors duration-180 focus-visible:shadow-glow focus-visible:outline-none",
            option.value === value ? "border-brand-300/60 bg-brand-500/35 text-foreground" : "border-transparent text-text-2 hover:bg-white/[0.07] hover:text-foreground",
          )}
        >
          {option.icon ?? (option.hue && <Lamp hue={option.hue} />)}
          {option.label}
          <span className={cn("text-[12px] tabular-nums", option.value === value ? "text-brand-200" : "text-text-3")}>{option.count}</span>
        </button>
      ))}
    </div>
  );
}
