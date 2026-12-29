// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Prepared disks (ADR 0029): which images are being prepared, what is shown when and in which words. No imports
 *  but types: `node --test` runs it as it is. */

import type { PrepareError, PrepareProgress } from "@/shared/lib/ipc";

/** `progress` is null until the service reports. */
export interface Preparing {
  progress: PrepareProgress | null;
}

/** By image id; an image that is not there is not being prepared, as far as this window has heard. */
export type PrepareStates = Record<string, Preparing>;

export type PrepareAction =
  | { type: "started"; image: string }
  | { type: "progress"; progress: PrepareProgress }
  | { type: "ended"; image: string }
  | { type: "failed"; image: string; error: PrepareError }
  | { type: "reset" };

export function reduce(states: PrepareStates, action: PrepareAction): PrepareStates {
  switch (action.type) {
    case "started":
      return { ...states, [action.image]: states[action.image] ?? { progress: null } };
    case "progress":
      return { ...states, [action.progress.image]: { progress: action.progress } };
    case "ended":
      return without(states, action.image);
    case "failed":
      // `busy`: it is being prepared already, asked for elsewhere; its events follow.
      return action.error.kind === "busy" ? states : without(states, action.image);
    case "reset":
      return {};
  }
}

function without(states: PrepareStates, image: string): PrepareStates {
  if (!(image in states)) return states;
  const rest = { ...states };
  delete rest[image];
  return rest;
}

/** What to tell of a failure; `null`: nothing, the user asked for it. */
export function failureText(error: PrepareError): string | null {
  return error.kind === "cancelled" ? null : error.message;
}

export type PreparedView = "hidden" | "offer" | "running" | "ready";

/** What an image shows about its prepared disk; `supported`: the service has `images.prepare`. */
export function preparedView(supported: boolean, prepared: boolean, preparing: Preparing | undefined): PreparedView {
  if (!supported) return "hidden";
  if (preparing) return "running";
  return prepared ? "ready" : "offer";
}

const STAGES: Record<PrepareProgress["stage"], string> = {
  boot: "Starting Android",
  settle: "Waiting until it is quiet",
  stop: "Shutting down",
  keep: "Keeping the disk",
};

/** The line and the bar of a running preparation; the share is of the stage, `null` when it cannot be told. */
export function progressView(progress: PrepareProgress | null): { text: string; percent: number | null } {
  if (!progress) return { text: "Preparing…", percent: null };
  const { stage, percent } = progress;
  // Shutting down and keeping the disk report only their start and end.
  const told = stage === "boot" || stage === "settle" || percent === 100;
  return { text: told ? `${STAGES[stage]} · ${percent}%` : STAGES[stage], percent: told ? percent : null };
}

/** Whether a new device may start from the image's prepared disk. A device with layers starts from the plain image. */
export type PreparedChoice = "hidden" | "offered" | "not_with_layers";

export function preparedChoice(supported: boolean, prepared: boolean, layers: number): PreparedChoice {
  if (!supported || !prepared) return "hidden";
  return layers > 0 ? "not_with_layers" : "offered";
}

/** `prepared` of a new device: only the refusal is said, the service's default is the prepared disk. */
export function preparedParam(choice: PreparedChoice, on: boolean): false | undefined {
  return choice === "offered" && !on ? false : undefined;
}
