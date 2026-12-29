// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";

const CoverContext = React.createContext<(covered: boolean) => void>(() => {});
/** Told whether the page's content reaches the planet's edge at the bottom of the window. */
export const CoverTarget = CoverContext.Provider;

/** Where the planet's light begins, from the window's lower edge (`Ground`). */
const horizon = () => Math.min(160, Math.max(64, window.innerHeight * 0.11)) + 32;

interface PageBodyProps {
  /** A bar floats over the lower edge of the window: the page ends above it. */
  barred?: boolean;
  children: React.ReactNode;
}

/** The part of a page that scrolls under its head. */
export function PageBody({ barred, children }: PageBodyProps) {
  const cover = React.useContext(CoverContext);
  const content = React.useRef<HTMLDivElement>(null);
  React.useLayoutEffect(() => {
    const element = content.current;
    if (!element) return;
    const measure = () => {
      const scrolled = element.parentElement?.scrollTop ?? 0;
      cover(element.getBoundingClientRect().bottom + scrolled > window.innerHeight - horizon());
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    window.addEventListener("resize", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
      cover(false);
    };
  }, [cover]);
  return (
    <div data-barred={barred || undefined} className={cn("lx-scroll min-h-0 flex-1 pr-5 pl-8", barred ? "mb-[84px] pb-4" : "pb-8")}>
      <div ref={content}>{children}</div>
    </div>
  );
}
