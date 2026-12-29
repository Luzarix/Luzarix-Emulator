// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The choices the create and settings dialogs offer. No imports but types: `node --test` can run it. */

import type { DraftHardware, Profile } from "@/shared/lib/ipc";

/** Screens a device can have; the first one suits software graphics best (no GPU in phase A). */
export const SCREENS = [
  { value: "phone", label: "Phone", hint: "720 × 1280", width: 720, height: 1280, dpi: 320 },
  { value: "phone-hd", label: "Phone HD", hint: "1080 × 2400", width: 1080, height: 2400, dpi: 420 },
  { value: "phone-qhd", label: "Phone QHD", hint: "1440 × 3120", width: 1440, height: 3120, dpi: 560 },
  { value: "tablet", label: "Tablet", hint: "1600 × 2560", width: 1600, height: 2560, dpi: 320 },
] as const;

export type ScreenPreset = (typeof SCREENS)[number]["value"];

export const CPUS = [2, 4, 6] as const;
export const MEMORY_MIB = [2048, 3072, 4096, 6144] as const;
export const REFRESH_HZ = [30, 60, 90, 120] as const;

/** The highest rate a display of this size can have (the service's limit, ADR 0042): the guest is told the rate as a
 *  pixel clock of 16 bits (EDID), with margins around the picture. Rates up to 60 Hz are always possible. */
export function mostHz(width: number, height: number): number {
  return Math.max(60, Math.floor((65535 * 10_000) / ((width + 560) * (height + 50))));
}

/** The rates to offer for a display of this size; all of them while the size is unknown. */
export function refreshChoices(width: number | undefined, height: number | undefined): number[] {
  if (width === undefined || height === undefined) return [...REFRESH_HZ];
  const most = mostHz(width, height);
  return REFRESH_HZ.filter((hz) => hz <= most);
}

export const GENERATIONS = ["2g", "3g", "4g", "5g"] as const;

export interface ScreenSize {
  width: number;
  height: number;
  dpi: number;
}

/** A new device's hardware: what is left out, the service decides. */
export function profileOf({ width, height, dpi }: ScreenSize, cpus?: number, memory?: number): DraftHardware {
  return { width, height, dpi, ...(cpus !== undefined && { cpus }), ...(memory !== undefined && { memory_mib: memory }) };
}

/** The preset with exactly this size; `undefined` for another one. */
export function presetOf(size: Partial<ScreenSize>) {
  return SCREENS.find((item) => item.width === size.width && item.height === size.height && item.dpi === size.dpi);
}

export const POWER = [
  { value: "performance", label: "Performance", says: "The full drawing rate, also while nobody watches the device." },
  { value: "balanced", label: "Balanced", says: "Half the drawing rate while nobody watches it. When idle, it gives way to other programs." },
  { value: "eco", label: "Eco", says: "A third of the drawing rate while nobody watches it. When idle, it also runs at a low clock." },
];

export function screenLabel(profile: Profile): string {
  return `${profile.width} × ${profile.height}`;
}
