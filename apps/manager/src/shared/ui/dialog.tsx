// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Dialog as Primitive } from "radix-ui";
import { X } from "lucide-react";
import { cn } from "@/shared/lib/cn";

interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  className?: string;
  children: React.ReactNode;
  /** A column of its own at the left, over the whole height. */
  aside?: React.ReactNode;
  /** Under the title, in sight while the content scrolls: the sections of a long dialog. */
  head?: React.ReactNode;
  /** Stays in sight above the footer however long the content is: why the last try was refused. */
  notice?: React.ReactNode;
  footer?: React.ReactNode;
}

/** What opened a dialog, for the focus to go back to. A menu is gone by then: its button stands for it. */
function openerOf(focused: Element | null): HTMLElement | null {
  const menu = focused?.closest("[role=menu]");
  const opener = menu ? document.getElementById(menu.getAttribute("aria-labelledby") ?? "") : focused;
  return opener instanceof HTMLElement ? opener : null;
}

/** A raised panel over the dimmed window. */
export function Dialog({ open, onOpenChange, title, description, className, children, aside, head, notice, footer }: DialogProps) {
  const opener = React.useRef<HTMLElement | null>(null);
  const shown = React.useRef(false);
  // While the dialog is being made: a field with `autoFocus` has the focus before anything else is told.
  if (open !== shown.current) {
    shown.current = open;
    if (open) opener.current = openerOf(document.activeElement);
  }
  return (
    <Primitive.Root open={open} onOpenChange={onOpenChange}>
      <Primitive.Portal>
        <Primitive.Overlay className="fixed inset-0 z-40 animate-fade-in bg-abyss/75" />
        <Primitive.Content
          // On the dialog itself, not on "Close"; a field with `autoFocus` keeps the focus it has.
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            (event.currentTarget as HTMLElement).focus();
          }}
          // By itself it goes back only to a trigger of the dialog's own, and ours are opened from anywhere.
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            opener.current?.focus();
          }}
          className={cn(
            "lx-float fixed inset-0 z-50 m-auto flex h-fit max-h-[94vh] w-[min(560px,92vw)] animate-pop overflow-hidden rounded-[24px] focus:outline-none",
            className,
          )}
        >
          <span aria-hidden className="lx-lit-edge z-10" />
          {aside}
          <div className="flex min-h-0 min-w-0 flex-1 flex-col">
            <div className="flex items-start justify-between gap-4 px-6 pt-5 pb-1">
              <div className="min-w-0">
                <Primitive.Title className="text-[19px] leading-7 font-semibold tracking-[-0.02em]">{title}</Primitive.Title>
                {description && <Primitive.Description className="mt-0.5 text-[13px] leading-relaxed text-text-2">{description}</Primitive.Description>}
              </div>
              <Primitive.Close
                aria-label="Close"
                className="-mt-0.5 -mr-2 grid size-8 shrink-0 cursor-pointer place-items-center rounded-full text-text-2 transition-colors hover:bg-white/[0.08] hover:text-foreground focus-visible:shadow-glow focus-visible:outline-none"
              >
                <X className="size-4" />
              </Primitive.Close>
            </div>
            {head && <div className="px-6 pt-3 pb-1">{head}</div>}
            <div className="lx-scroll min-h-0 flex-1 pr-3 pb-5 pl-6">{children}</div>
            {notice && <div className="border-t border-white/[0.08] px-6 py-3">{notice}</div>}
            {footer && <div className="flex justify-end gap-2 border-t border-white/[0.08] bg-ink/25 px-6 py-4">{footer}</div>}
          </div>
        </Primitive.Content>
      </Primitive.Portal>
    </Primitive.Root>
  );
}
