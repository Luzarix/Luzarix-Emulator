// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What the manager says about a device that ended on its own (ADR 0046). No imports but types: `node --test` runs it. */

import type { StateReport, StopCause } from "@/shared/lib/ipc";

const CAUSES: Record<StopCause, string> = {
  gpu_lost: "the graphics card was reset",
  vm_failed: "the virtual machine failed",
  not_responding: "it stopped answering",
};

/** Why a device that failed is off, for its card. */
export function failureText(report: StateReport): string {
  const why = report.cause ? CAUSES[report.cause] : null;
  return why ? why[0].toUpperCase() + why.slice(1) : (report.error ?? "It ended unexpectedly");
}

/** The message for a state report, or `null`. `last`: the cause the device ended for before this start. */
export function endedMessage(report: StateReport, name: string, last: StopCause | undefined): { text: string; error: boolean } | null {
  if (report.restart) {
    const why = last ? CAUSES[last] : "it ended unexpectedly";
    return { text: `${name}: ${why} — starting again (${report.restart.attempt} of ${report.restart.of})`, error: false };
  }
  if (report.state !== "stopped") return null;
  if (report.cause) return { text: `${name}: ${CAUSES[report.cause]}, the device stopped`, error: true };
  return report.error ? { text: `${name}: ${report.error}`, error: true } : null;
}
