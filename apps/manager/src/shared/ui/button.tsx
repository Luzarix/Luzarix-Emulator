// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/shared/lib/cn";

const BLUE = "bg-[linear-gradient(180deg,#4a7bf9,var(--lx-blue-500)_52%,var(--lx-blue-600))]";
const GLASS = "border border-white/[0.14] bg-white/[0.05] text-foreground shadow-[inset_0_1px_0_rgba(255,255,255,.07)]";

/** The Luzarix website's buttons. One `primary` per view; `light` instead of it on a hero (an empty page). */
export const buttonVariants = cva(
  [
    "relative isolate inline-flex shrink-0 cursor-pointer items-center justify-center gap-2 rounded-full font-medium whitespace-nowrap select-none",
    "transition-[background-color,box-shadow,color,scale,border-color,opacity] duration-180 ease-lx",
    "focus-visible:shadow-glow focus-visible:outline-none active:scale-[0.97] disabled:pointer-events-none disabled:opacity-45",
    "[&_svg]:pointer-events-none [&_svg]:shrink-0",
  ],
  {
    variants: {
      variant: {
        primary: [
          BLUE,
          "text-white shadow-[inset_0_1px_0_rgba(255,255,255,.28),0_8px_24px_-10px_rgba(46,91,240,.9)]",
          "hover:shadow-[inset_0_1px_0_rgba(255,255,255,.34),0_0_0_1px_rgba(143,176,255,.4),0_10px_34px_-8px_rgba(46,91,240,.95)]",
        ],
        light: [
          "bg-[linear-gradient(180deg,#ffffff,#dfe7fb)] text-abyss",
          "shadow-[inset_0_-1px_0_rgba(11,17,32,.12),0_8px_28px_-12px_rgba(185,204,255,.8)] hover:shadow-[inset_0_-1px_0_rgba(11,17,32,.12),0_10px_36px_-8px_rgba(185,204,255,1)]",
        ],
        secondary: [GLASS, "hover:border-white/25 hover:bg-white/[0.1]"],
        /* The main action of one card among many: glass until the pointer or the focus is on its card (`group/lit`). */
        card: [
          GLASS,
          "before:absolute before:-inset-px before:-z-10 before:rounded-full before:bg-[linear-gradient(180deg,#4a7bf9,var(--lx-blue-500)_52%,var(--lx-blue-600))] before:shadow-[inset_0_1px_0_rgba(255,255,255,.28)]",
          "before:opacity-0 before:transition-opacity before:duration-180 group-hover/lit:before:opacity-100 focus-visible:before:opacity-100 disabled:before:hidden",
        ],
        ghost: "text-muted-foreground hover:bg-white/[0.07] hover:text-foreground",
        destructive: "border border-danger/40 bg-danger/12 text-danger-text hover:bg-danger/22",
      },
      size: {
        sm: "h-8 px-3.5 text-[13px] [&_svg]:size-3.5",
        md: "h-10 px-5 text-sm [&_svg]:size-4",
        lg: "h-11 px-6 text-[15px] [&_svg]:size-[18px]",
        icon: "size-9 [&_svg]:size-[18px]",
        "icon-sm": "size-8 [&_svg]:size-4",
      },
    },
    defaultVariants: { variant: "primary", size: "md" },
  },
);

export interface ButtonProps extends React.ComponentProps<"button">, VariantProps<typeof buttonVariants> {}

export function Button({ className, variant, size, type, ref, ...props }: ButtonProps) {
  const button = useKeptFocus(props.disabled === true, ref);
  return <button ref={button} type={type ?? "button"} className={cn(buttonVariants({ variant, size }), className)} {...props} />;
}

/** The web view takes the focus from a button that is switched off while its work goes on. It comes back with the button,
 *  unless it has gone to another control meanwhile. */
function useKeptFocus(disabled: boolean, outer: React.Ref<HTMLButtonElement> | undefined) {
  const button = React.useRef<HTMLButtonElement>(null);
  const had = React.useRef(false);
  React.useEffect(() => {
    const node = button.current;
    const got = () => (had.current = true);
    const lost = () => (had.current = node?.disabled === true);
    node?.addEventListener("focus", got);
    node?.addEventListener("blur", lost);
    return () => (node?.removeEventListener("focus", got), node?.removeEventListener("blur", lost));
  }, []);
  React.useEffect(() => {
    // The page or the dialog around the button has the focus: nobody has taken it.
    if (!disabled && had.current && document.activeElement?.contains(button.current)) button.current?.focus();
  }, [disabled]);
  // The menu or the hint that the button opens holds it too.
  return React.useCallback(
    (node: HTMLButtonElement | null) => {
      button.current = node;
      if (typeof outer === "function") outer(node);
      else if (outer) outer.current = node;
    },
    [outer],
  );
}
