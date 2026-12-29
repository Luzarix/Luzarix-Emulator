// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";

/** `leading-5`, in pixels. */
const LINE_HEIGHT = 20;

interface JsonEditorProps {
  value: string;
  onChange: (value: string) => void;
  /** The line to mark: broken JSON or the member the service refused. */
  marked: number | null;
}

/** Text with line numbers: a plain text area and a gutter that scrolls with it. */
export function JsonEditor({ value, onChange, marked }: JsonEditorProps) {
  const gutter = React.useRef<HTMLDivElement>(null);
  const area = React.useRef<HTMLTextAreaElement>(null);
  const lines = value.split("\n").length;
  // A marked line out of sight is brought to the middle; the gutter follows through `onScroll`.
  React.useEffect(() => {
    const text = area.current;
    if (marked === null || !text) return;
    const top = (marked - 1) * LINE_HEIGHT;
    if (top < text.scrollTop || top > text.scrollTop + text.clientHeight - 2 * LINE_HEIGHT) {
      text.scrollTop = Math.max(0, top - text.clientHeight / 2);
    }
  }, [marked]);
  return (
    <div className="flex min-h-[200px] grow basis-0 overflow-hidden rounded-[14px] border border-control bg-ink/60 font-mono text-[12px] leading-5 focus-within:border-brand-400 focus-within:shadow-glow">
      <div ref={gutter} aria-hidden className="shrink-0 overflow-hidden border-r border-white/[0.06] py-2 text-right text-text-3 select-none">
        {Array.from({ length: lines }, (_, index) => (
          <div key={index} className={cn("px-2", marked === index + 1 && "bg-danger/25 text-danger-text")}>
            {index + 1}
          </div>
        ))}
        {/* Room for the text area's horizontal scroll bar. */}
        <div className="h-5" />
      </div>
      <textarea
        ref={area}
        aria-label="Configuration as JSON"
        aria-invalid={marked !== null}
        className="min-w-0 flex-1 resize-none bg-transparent px-3 py-2 whitespace-pre text-foreground focus:outline-none"
        wrap="off"
        spellCheck={false}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onScroll={(event) => {
          if (gutter.current) gutter.current.scrollTop = event.currentTarget.scrollTop;
        }}
      />
    </div>
  );
}
