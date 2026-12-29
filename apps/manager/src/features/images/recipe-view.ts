// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The words about recipes and the layers made of them. Type imports only, so that `node --test` runs it. */

import type { Image, Layer } from "@/shared/lib/ipc";
import type { RecipeNote, RecipeReport } from "./recipe-ipc";

export function noteLine(note: RecipeNote): string {
  const member = note.member ? `${note.member}: ` : "";
  return `recipe.json:${note.line}: ${member}${note.message}`;
}

export interface Part {
  label: string;
  items: string[];
}

const SETUP: Record<string, string> = { properties: "properties", settings: "settings", scripts: "scripts", apps: "apps for the user" };

/** What the layer will hold, one part per kind; empty kinds are left out. */
export function contents(report: RecipeReport): Part[] {
  const apps = report.apps.map((app) => `${app.package} ${app.version_name} (${app.install})`);
  const parts: Part[] = [
    { label: "Apps", items: apps },
    { label: "Files", items: report.files ? [`${report.files} ${report.files === 1 ? "file" : "files"}`] : [] },
    { label: "Left-out apps of the image", items: report.removed },
    { label: "Done by the device at its start", items: report.setup.map((part) => SETUP[part] ?? part) },
    { label: "Scripts, run as root in the device", items: report.scripts },
  ];
  return parts.filter((part) => part.items.length > 0);
}

export interface BuildProgress {
  stage: string;
  percent: number;
}

const STAGES: Record<string, string> = { check: "Checking", read: "Reading the files", build: "Building" };

export function progressText(progress: BuildProgress | null): string {
  if (!progress) return "Waiting for the service…";
  return `${STAGES[progress.stage] ?? progress.stage} · ${progress.percent}%`;
}

/** The layers made from recipes, the newest first. */
export function recipeLayers(layers: Layer[]): Layer[] {
  return layers.filter((layer) => layer.recipe).sort((a, b) => b.added_at_ms - a.added_at_ms);
}

/** The Android a layer is for: the service names an API level and an architecture, not an image. */
export function baseText(layer: Layer, images: Image[]): string {
  const named = layer.recipe?.image;
  const image = images.find((item) => item.id === named) ?? images.find((item) => item.arch === layer.arch && item.api_level === layer.api_level);
  const api = layer.api_level ? `API ${layer.api_level}` : "";
  return [image ? `Android ${image.android}` : api, layer.arch, named].filter(Boolean).join(" · ");
}

export function usedBy(devices: number): string {
  return devices ? `used by ${devices} ${devices === 1 ? "device" : "devices"}` : "not used";
}
