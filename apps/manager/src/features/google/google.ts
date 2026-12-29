// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Device, Image, Layer } from "@/shared/lib/ipc";

/** What a device with the user's Google services package can and cannot do (ADR 0012). Shown wherever the
 *  package is offered: the emulator ships no Google apps and does not hide that it is an emulator. */
export const LIMITS = [
  "Not Play Protect certified: Google may ask you to register the device before you can sign in.",
  "Apps that require Play Integrity (banking, some games) do not run.",
  "The package is yours: Luzarix never downloads or ships Google apps.",
];

/** The user's Google services package, if one was added. */
/** The newest Google services layer: a refreshed one (ADR 0016) takes the place of the older for new devices. */
export function googleLayer(layers: Layer[]): Layer | undefined {
  return layers
    .filter((layer) => layer.kind === "google_services")
    .sort((a, b) => b.added_at_ms - a.added_at_ms)[0];
}

/** Whether a device made from `image` can carry `layer`. */
export function fits(layer: Layer, image: Image | undefined): boolean {
  if (!image || !(image.features ?? []).includes("layers")) return false;
  return layer.arch === image.arch && (layer.api_level === 0 || layer.api_level === image.api_level);
}

/** Whether the device has the Google services package. */
export function hasGoogle(device: Device, layers: Layer[]): boolean {
  const google = googleLayer(layers);
  return google !== undefined && device.layers.includes(google.id);
}
