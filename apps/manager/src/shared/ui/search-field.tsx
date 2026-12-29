// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Search, X } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { Input } from "./field";

interface SearchFieldProps extends Omit<React.ComponentProps<"input">, "value" | "onChange"> {
  value: string;
  onChange: (value: string) => void;
  /** What is searched; also its placeholder. */
  label: string;
}

/** A field that narrows a list; its cross, or Escape, shows everything again. */
export function SearchField({ value, onChange, label, className, onKeyDown, ...props }: SearchFieldProps) {
  return (
    <div className={cn("relative min-w-0", className)}>
      <Search aria-hidden className="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-text-3" />
      <Input
        aria-label={label}
        placeholder={label}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          onKeyDown?.(event);
          if (event.key === "Escape") onChange("");
        }}
        className="h-9 pr-9 pl-10 text-[13px]"
        {...props}
      />
      {value && (
        <button
          type="button"
          aria-label="Clear the search"
          onClick={() => onChange("")}
          className="absolute top-1/2 right-1 grid size-8 -translate-y-1/2 cursor-pointer place-items-center rounded-full text-text-2 hover:text-foreground focus-visible:shadow-glow focus-visible:outline-none"
        >
          <X className="size-4" />
        </button>
      )}
    </div>
  );
}
