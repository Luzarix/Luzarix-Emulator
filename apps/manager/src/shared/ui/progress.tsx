// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { cn } from "@/shared/lib/cn";

interface ProgressProps {
  /** What goes on, for a screen reader. */
  label: string;
  percent: number | null;
  className?: string;
}

/** A thin bar in the brand's gradient. `percent` moves smoothly (progress arrives about twice a second); `null` shows a
 *  running light while the share cannot be told. */
export function Progress({ label, percent, className }: ProgressProps) {
  const share = percent === null ? null : Math.max(2, Math.min(100, percent));
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent === null ? undefined : Math.round(percent)}
      className={cn("relative h-1.5 overflow-hidden rounded-full bg-ink/70 shadow-[inset_0_0_0_1px_rgba(170,192,255,.1)]", className)}
    >
      {share === null ? (
        <span className="absolute inset-y-0 w-1/3 animate-progress-run rounded-full bg-[linear-gradient(90deg,transparent,var(--lx-blue-400),var(--lx-cyan),transparent)]" />
      ) : (
        // Slid in from the left, not widened: the compositor moves it alone.
        <span
          style={{ transform: `translateX(${share - 100}%)` }}
          className="absolute inset-0 rounded-full bg-[linear-gradient(90deg,var(--lx-blue-500),var(--lx-blue-400)_60%,var(--lx-cyan))] transition-transform duration-700 ease-linear"
        />
      )}
    </div>
  );
}

/** What is being done, over its bar. Of `text` ("Copying · 38% · …") a screen reader says the step alone, when it changes:
 *  the numbers behind it change twice a second. */
export function Stage({ text, percent, className }: { text: string; percent: number | null; className?: string }) {
  const end = text.indexOf(" · ");
  const step = end < 0 ? text : text.slice(0, end);
  return (
    <div className={cn("flex flex-col gap-2 text-[12px] text-text-2 tabular-nums", className)}>
      <p className="truncate">
        <span role="status">{step}</span>
        {text.slice(step.length)}
      </p>
      <Progress label={step} percent={percent} />
    </div>
  );
}
