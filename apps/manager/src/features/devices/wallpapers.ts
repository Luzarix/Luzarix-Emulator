// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import aurora from "@/assets/wallpapers/aurora.webp";
import eclipse from "@/assets/wallpapers/eclipse.webp";
import flow from "@/assets/wallpapers/flow.webp";
import horizon from "@/assets/wallpapers/horizon.webp";
import modules from "@/assets/wallpapers/modules.webp";

/** Previews of the brand wallpapers (`scripts/build_wallpaper_thumbs.py`) and their names. */
export const WALLPAPERS: Record<string, { preview: string; title: string }> = {
  aurora: { preview: aurora, title: "Aurora" },
  eclipse: { preview: eclipse, title: "Eclipse" },
  flow: { preview: flow, title: "Flow" },
  horizon: { preview: horizon, title: "Horizon" },
  modules: { preview: modules, title: "Modules" },
};

export function wallpaperPreview(variant: string): string | undefined {
  return WALLPAPERS[variant]?.preview;
}
