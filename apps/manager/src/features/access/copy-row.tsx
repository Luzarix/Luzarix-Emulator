// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Check, Copy } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { useToast } from "@/shared/ui/toaster";

/** A read-only value with a copy button; `children`: what else can be done with it, beside its name. The value goes to the clipboard only: not into a toast or a log. */
export function CopyRow({ label, value, children }: { label: string; value: string; children?: React.ReactNode }) {
  const toast = useToast();
  const [copied, setCopied] = React.useState(false);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      toast("Could not copy: select the text and press Ctrl+C", "error");
    }
  };

  return (
    <div className="flex flex-col gap-2">
      <div className="flex min-h-5 items-center justify-between gap-3">
        <span className="text-[13px] font-medium">{label}</span>
        {children}
      </div>
      <div className="flex items-center gap-2 rounded-[12px] border border-white/[0.12] bg-ink/50 py-1 pr-1 pl-3.5">
        <code className="min-w-0 flex-1 py-1.5 font-mono text-[12px] leading-snug break-all select-all">{value}</code>
        <Button size="sm" variant="ghost" aria-label={`${copied ? "Copied" : "Copy"}: ${label}`} className="min-w-[88px] shrink-0 self-start" onClick={copy}>
          {copied ? <Check /> : <Copy />} {copied ? "Copied" : "Copy"}
        </Button>
      </div>
    </div>
  );
}
