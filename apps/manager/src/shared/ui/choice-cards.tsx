// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { Badge } from "./badge";

export interface CardOption<T extends string> {
  value: T;
  title: string;
  text: string;
  disabled?: boolean;
  /** Beside the title: `Default`. */
  badge?: string;
}

interface ChoiceCardsProps<T extends string> {
  label: string;
  value: T;
  options: CardOption<T>[];
  onChange: (value: T) => void;
  className?: string;
}

/** One of a few choices that each need a sentence. */
export function ChoiceCards<T extends string>({ label, value, options, onChange, className }: ChoiceCardsProps<T>) {
  const name = React.useId();
  return (
    <fieldset className="min-w-0">
      <legend className="mb-2 text-[13px] font-medium">{label}</legend>
      <div className={cn("grid gap-2", className)}>
        {options.map((option) => (
          <label
            key={option.value}
            className={cn(
              "flex items-start gap-3 rounded-[14px] border border-white/[0.12] bg-white/[0.03] px-3.5 py-3 text-[13px] transition-[border-color,background-color] duration-180 has-focus-visible:shadow-glow",
              "has-checked:border-brand-300/75 has-checked:bg-brand-500/20",
              option.disabled ? "opacity-55" : "cursor-pointer hover:border-white/25",
            )}
          >
            <input
              type="radio"
              name={name}
              checked={option.value === value}
              disabled={option.disabled}
              onChange={() => onChange(option.value)}
              className="lx-mark mt-0.5 rounded-full"
            />
            <span className="min-w-0">
              <span className="flex flex-wrap items-center gap-x-2 gap-y-1 font-medium">
                {option.title}
                {option.badge && <Badge className="h-[18px] px-1.5 text-[11px]">{option.badge}</Badge>}
              </span>
              <span className="mt-0.5 block text-[12px] leading-snug break-words text-text-2">{option.text}</span>
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/** A small box to tick, for one of a list. */
export function CheckBox({ className, ...props }: Omit<React.ComponentProps<"input">, "type">) {
  return <input type="checkbox" className={cn("lx-mark rounded-[5px]", className)} {...props} />;
}
