// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Switch as Primitive } from "radix-ui";
import { cn } from "@/shared/lib/cn";

/** On or off; on, it is lit. */
export function Switch({ className, ...props }: React.ComponentProps<typeof Primitive.Root>) {
  return (
    <Primitive.Root
      className={cn(
        "inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border border-control bg-ink/60 px-[3px]",
        "transition-[background-color,box-shadow,border-color] duration-180 ease-lx focus-visible:shadow-glow focus-visible:outline-none",
        "data-[state=checked]:border-brand-300/80 data-[state=checked]:bg-brand-500 data-[state=checked]:shadow-[0_0_18px_-4px_rgba(91,140,255,.9)] disabled:cursor-default disabled:opacity-50",
        className,
      )}
      {...props}
    >
      <Primitive.Thumb className="block size-4 rounded-full bg-text-2 shadow-[0_1px_3px_rgba(0,0,0,.4)] transition-[translate,background-color] duration-180 ease-lx data-[state=checked]:translate-x-5 data-[state=checked]:bg-white" />
    </Primitive.Root>
  );
}

interface SwitchRowProps {
  label: string;
  hint?: React.ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
  className?: string;
}

/** What is switched and what that means, with the switch at the right; the whole row can be pressed. */
export function SwitchRow({ label, hint, checked, disabled, onChange, className }: SwitchRowProps) {
  return (
    <label className={cn("flex min-h-8 justify-between gap-5 text-[13px]", hint ? "items-start" : "items-center", disabled ? "cursor-default" : "cursor-pointer", className)}>
      <span className="min-w-0">
        <span className={cn("block font-medium", disabled && "text-text-2")}>{label}</span>
        {hint && <span className="mt-1 block text-[12px] leading-snug text-text-3">{hint}</span>}
      </span>
      <Switch checked={checked} disabled={disabled} onCheckedChange={onChange} />
    </label>
  );
}
