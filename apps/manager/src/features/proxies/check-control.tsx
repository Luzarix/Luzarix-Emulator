// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { ChevronDown, RefreshCw, Square } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { serviceName } from "./check-service";
import { useProxies } from "./proxies-provider";
import { ServiceMenu } from "./service-menu";

interface CheckControlProps {
  label: string;
  disabled?: boolean;
  /** Checks go on, and this stops them. */
  onStop?: () => void;
  onCheck: () => void;
}

/** A check and what it asks, in one control: `Check all | via Automatic`. */
export function CheckControl({ label, disabled, onStop, onCheck }: CheckControlProps) {
  const { service } = useProxies();
  const via = `Check via: ${serviceName(service)}`;
  return (
    <div className="flex shrink-0 rounded-full border border-white/[0.14] bg-white/[0.05] shadow-[inset_0_1px_0_rgba(255,255,255,.07)]">
      {/* One button for both: the focus stays where it was pressed. */}
      <Button variant="ghost" disabled={disabled} onClick={onStop ?? onCheck} className="h-[38px] rounded-r-[8px] pr-3 pl-4 text-foreground">
        {onStop ? <Square className="fill-current" /> : <RefreshCw />} {onStop ? "Stop" : label}
      </Button>
      <span aria-hidden className="my-2.5 w-px bg-white/[0.16]" />
      <ServiceMenu>
        <Button variant="ghost" title={via} aria-label={via} className="h-[38px] max-w-[180px] gap-1.5 rounded-l-[8px] px-3 text-[13px]">
          <span className="truncate">via {serviceName(service)}</span>
          <ChevronDown />
        </Button>
      </ServiceMenu>
    </div>
  );
}
