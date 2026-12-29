// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Images made of a system image of the user's over an installed one (ADR 0047). No imports but types: `node --test` runs it. */

import type { Image } from "@/shared/lib/ipc";

export const NO_COPIES = "Its devices cannot be copied or prepared for fast start: without the Luzarix agent every copy would be the same device to apps.";

/** The service's rule (`has_agent`): only of an image made of a system image is it known that the agent is not in it. */
export function lacksAgent(image: Pick<Image, "made_of" | "features"> | undefined): boolean {
  return Boolean(image?.made_of) && !image?.features?.includes("agent");
}

/** The images whose board a system image can get. */
export function baseCandidates<T extends Pick<Image, "made_of">>(images: readonly T[]): T[] {
  return images.filter((image) => !image.made_of);
}

/** What an image has of Google, by the `variant` of its pack (`docs/packs.md`); nothing to say for `none`. */
export function googleText(variant: string): string {
  if (variant === "none" || variant === "") return "";
  return variant === "gapps" ? "with Google services" : variant === "microg" ? "with microG" : `Google services: ${variant}`;
}

export function madeOfText(made: NonNullable<Image["made_of"]>): string {
  return `Made of ${made.system} (build ${made.build}) over ${made.base} ${made.base_version}`;
}
