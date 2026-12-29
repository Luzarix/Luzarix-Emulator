// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import icon from "@/assets/luzarix-icon.svg";
import { cn } from "@/shared/lib/cn";

/** The Luzarix app icon (brand export, `LicenseRef-Luzarix-Brand`). */
export function Logo({ className }: { className?: string }) {
  return <img src={icon} alt="" draggable={false} className={cn("size-6 rounded-[7px]", className)} />;
}
