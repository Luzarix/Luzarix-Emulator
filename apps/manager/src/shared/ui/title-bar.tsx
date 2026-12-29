// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import { cn } from "@/shared/lib/cn";

/** The window's own title bar (the windows have no system frame): drag area and window buttons. */
export function TitleBar({
  children,
  center,
  maximizable = true,
  height = 40,
  className,
}: {
  children?: React.ReactNode;
  /** In the middle of the bar, whatever stands at its sides: the pages of the manager. */
  center?: React.ReactNode;
  maximizable?: boolean;
  /** CSS pixels; device windows report it to keep their proportions. */
  height?: number;
  className?: string;
}) {
  const window = getCurrentWindow();
  return (
    <header data-tauri-drag-region style={{ height }} className={cn("flex shrink-0 items-center gap-3 pr-1 pl-3", className)}>
      <div data-tauri-drag-region className="flex min-w-0 flex-1 basis-0 items-center gap-2.5">
        {children}
      </div>
      {center}
      <div data-tauri-drag-region className={cn("flex items-center justify-end gap-0.5", center !== undefined && "flex-1 basis-0")}>
        <WindowButton label="Minimize" onClick={() => window.minimize()}>
          <Minus className="size-4" />
        </WindowButton>
        {maximizable && (
          <WindowButton label="Maximize" onClick={() => window.toggleMaximize()}>
            <Square className="size-3" />
          </WindowButton>
        )}
        <WindowButton label="Close" onClick={() => window.close()} danger>
          <X className="size-4" />
        </WindowButton>
      </div>
    </header>
  );
}

function WindowButton({ label, onClick, danger, children }: { label: string; onClick: () => void; danger?: boolean; children: React.ReactNode }) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      className={cn(
        "grid h-8 w-10 place-items-center rounded-[10px] text-text-2 transition-colors duration-150 focus-visible:shadow-glow focus-visible:outline-none",
        danger ? "hover:bg-danger/80 hover:text-white" : "hover:bg-white/[0.07] hover:text-foreground",
      )}
    >
      {children}
    </button>
  );
}
