// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Why devices cannot start, in the manager's words. No imports but types: `node --test` runs it as it is. */

import type { FirstRun, Problem } from "@/shared/lib/ipc";

/** By the service's problem ids (lea/1 `service.info`); an id it does not know keeps the service's message. */
const TEXTS: Record<string, string> = {
  runtime_program: "A part of Luzarix Emulator that runs devices is missing. Install the emulator again.",
  runtime_pack: "The device runtime is not installed or is incomplete.",
  images_folder: "No Android image is installed: the images folder does not exist.",
  virtualization_off: "Virtualization is switched off in the BIOS (UEFI) of this computer.",
  hypervisor_feature: "The Windows feature \"Windows Hypervisor Platform\" is not switched on.",
  hypervisor_idle: "Restart Windows to finish switching on the hypervisor.",
};

/** What keeps the computer itself from running devices; the hypervisor card tells it. */
export type HypervisorProblem = "virtualization_off" | "hypervisor_feature" | "hypervisor_idle";

const HYPERVISOR: HypervisorProblem[] = ["virtualization_off", "hypervisor_feature", "hypervisor_idle"];

export function hypervisorProblem(problems: Problem[]): HypervisorProblem | null {
  return HYPERVISOR.find((id) => problems.some((problem) => problem.id === id)) ?? null;
}

export function problemText(problem: Problem): string {
  return TEXTS[problem.id] ?? problem.message;
}

/** What the devices page warns about: the hypervisor card and the first-run card tell their own. `pending`: the
 *  first run has not answered yet, so what it may offer is not told twice. */
export function warnedProblems(problems: Problem[], offer: FirstRun | null, pending: boolean): Problem[] {
  const offered = (id: string) =>
    (id === "runtime_pack" && (offer ? offer.needs_runtime : pending)) ||
    (id === "images_folder" && (offer ? offer.needs_image : pending));
  return problems.filter((problem) => !offered(problem.id) && !HYPERVISOR.some((id) => id === problem.id));
}
