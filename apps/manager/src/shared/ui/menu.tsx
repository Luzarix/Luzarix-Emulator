// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { DropdownMenu as Primitive } from "radix-ui";
import { Check } from "lucide-react";
import { cn } from "@/shared/lib/cn";

export const Menu = Primitive.Root;
export const MenuTrigger = Primitive.Trigger;

export function MenuContent({ className, ...props }: React.ComponentProps<typeof Primitive.Content>) {
  return (
    <Primitive.Portal>
      <Primitive.Content
        sideOffset={6}
        collisionPadding={12}
        className={cn("lx-float z-50 max-w-[270px] min-w-[200px] origin-(--radix-dropdown-menu-content-transform-origin) animate-pop rounded-[16px] p-1.5", className)}
        {...props}
      />
    </Primitive.Portal>
  );
}

export function MenuItem({ className, danger, ...props }: React.ComponentProps<typeof Primitive.Item> & { danger?: boolean }) {
  return (
    <Primitive.Item
      className={cn(
        "flex min-h-9 cursor-pointer items-center gap-2.5 rounded-[10px] px-2.5 text-[13px] outline-none data-[disabled]:pointer-events-none data-[disabled]:opacity-45 [&_svg]:size-4 [&_svg]:shrink-0",
        danger ? "text-danger-text data-[highlighted]:bg-danger/15" : "data-[highlighted]:bg-white/[0.09] [&_svg]:text-brand-300",
        className,
      )}
      {...props}
    />
  );
}

/** One of several, of which one holds: in a `MenuChoices`. */
export function MenuChoice({ className, children, ...props }: React.ComponentProps<typeof Primitive.RadioItem>) {
  return (
    <Primitive.RadioItem
      className={cn("flex min-h-9 cursor-pointer items-center gap-2.5 rounded-[10px] px-2.5 text-[13px] outline-none data-[highlighted]:bg-white/[0.09]", className)}
      {...props}
    >
      <span className="min-w-0 flex-1 truncate">{children}</span>
      <Primitive.ItemIndicator>
        <Check className="size-4 text-brand-300" />
      </Primitive.ItemIndicator>
    </Primitive.RadioItem>
  );
}

export const MenuChoices = Primitive.RadioGroup;

/** What the choices under it decide. */
export function MenuLabel({ children }: { children: React.ReactNode }) {
  return <Primitive.Label className="px-2.5 pt-1.5 pb-1 text-[12px] leading-snug text-text-3">{children}</Primitive.Label>;
}

export function MenuSeparator() {
  return <Primitive.Separator className="mx-1.5 my-1 h-px bg-white/[0.09]" />;
}
