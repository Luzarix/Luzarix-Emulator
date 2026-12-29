// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";

interface PageHeadProps {
  title: string;
  /** One line about the page. */
  children?: React.ReactNode;
  /** With much to see on the page, a line of its own: its states to choose from (`FilterLine`), the search. */
  tools?: React.ReactNode;
  action?: React.ReactNode;
}

/** The head of a page: its name, one line about it, and at the right its main action. */
export function PageHead({ title, children, tools, action }: PageHeadProps) {
  const name = <h1 className="lx-heading-fade text-[28px] leading-9 font-semibold tracking-[-0.03em]">{title}</h1>;
  const line = "flex flex-wrap items-center gap-x-4 gap-y-1 text-[13px] text-text-2";
  const actions = action && <div className="flex shrink-0 items-center gap-2">{action}</div>;
  if (tools) {
    return (
      <header className="px-8 pt-5 pb-1">
        <div className="flex min-h-10 items-center justify-between gap-4">
          <div className="flex min-w-0 items-baseline gap-4">
            {name}
            {children && <div className={line}>{children}</div>}
          </div>
          {actions}
        </div>
        <div className="mt-3 flex items-center gap-3">{tools}</div>
      </header>
    );
  }
  return (
    <header className="flex items-center justify-between gap-4 px-8 pt-5 pb-2">
      <div className="min-w-0">
        {name}
        {children && <div className={cn(line, "mt-0.5 min-h-5")}>{children}</div>}
      </div>
      {actions}
    </header>
  );
}
