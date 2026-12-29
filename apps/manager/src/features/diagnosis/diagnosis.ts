// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What the "Diagnostic file" dialog asks for and says (ADR 0045). No imports: `node --test` runs it. */

export interface DiagnosisOptions {
  trace: boolean;
  memory: boolean;
}

export const TRACE_SECONDS = 10;

/** A trace is of what a device does now: none from one that does not run. */
export function asked(options: DiagnosisOptions, running: boolean): DiagnosisOptions {
  return { trace: options.trace && running, memory: options.memory };
}

export function busyText(options: DiagnosisOptions): string {
  return options.trace
    ? `Recording Android for ${TRACE_SECONDS} seconds, then collecting the logs. Keep doing what goes wrong.`
    : "Collecting the logs, the settings and the versions…";
}
