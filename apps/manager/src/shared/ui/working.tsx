// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { LoaderCircle } from "lucide-react";
import { cn } from "@/shared/lib/cn";

/** Something is being done; how long it takes cannot be told. */
export function Working({ className, children }: { className?: string; children: React.ReactNode }) {
  return (
    <p role="status" className={cn("flex items-start gap-2 text-[13px] leading-snug text-brand-300", className)}>
      <LoaderCircle aria-hidden className="mt-px size-4 shrink-0 animate-spin" />
      <span className="min-w-0">{children}</span>
    </p>
  );
}
