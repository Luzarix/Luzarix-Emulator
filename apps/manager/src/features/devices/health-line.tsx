// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { TriangleAlert } from "lucide-react";
import { plain } from "@/shared/lib/words";
import type { HealthIssue, HealthKind } from "@/shared/lib/ipc";

const LABELS: Record<HealthKind, string> = {
  anr: "Not responding",
  crash: "Crashed",
  native_crash: "Crashed",
  system_restart: "Android restarted",
  service_restarts: "Restarting again and again",
  low_memory: "Low memory",
  not_responding: "Android stopped answering",
};

/** How much an issue matters to the person at the device: the line names the worst one. */
const WEIGHT: Record<HealthKind, number> = {
  system_restart: 6,
  anr: 5,
  service_restarts: 4,
  native_crash: 3,
  crash: 2,
  low_memory: 1,
  not_responding: 7,
};

/** `/apex/…/bin/hw/android.hardware.gnss-service.example` → `android.hardware.gnss-service.example`. */
function shortName(process: string): string {
  return process.split("/").pop() || process;
}

function describe(issue: HealthIssue): string {
  const who = ["system_restart", "low_memory", "not_responding"].includes(issue.kind) ? "" : ` ${shortName(issue.process)}`;
  const times = issue.count > 1 ? ` ×${issue.count}` : "";
  return `${LABELS[issue.kind]}${who}${times}`;
}

/** Trouble inside Android since the device started (ADR 0014): the worst issue, the others on hover. */
export function HealthLine({ issues }: { issues: HealthIssue[] }) {
  if (!issues.length) return null;
  const worst = [...issues].sort((a, b) => WEIGHT[b.kind] - WEIGHT[a.kind] || b.count - a.count)[0];
  const details = issues.map((issue) => `${describe(issue)}${issue.reason ? ` — ${plain(issue.reason)}` : ""}`).join("\n");
  const others = issues.length - 1;
  return (
    <p title={details} className="flex min-w-0 items-center gap-1.5 text-[12px] text-warning">
      <TriangleAlert className="size-3.5 shrink-0" />
      <span className="truncate">{describe(worst)}</span>
      {others > 0 && <span className="shrink-0 text-text-3">+{others} more</span>}
    </p>
  );
}
