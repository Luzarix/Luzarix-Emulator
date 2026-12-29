// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { FilePlus, FolderOpen, Package, Smartphone, Trash2 } from "lucide-react";
import { api, errorMessage, type Image, type Layer } from "@/shared/lib/ipc";
import { bytes, date } from "@/shared/lib/format";
import { Button } from "@/shared/ui/button";
import { HueIcon } from "@/shared/ui/hue";
import { useToast } from "@/shared/ui/toaster";
import { ConfirmDialog, type Question } from "../access/confirm-dialog";
import { RecipeDialog } from "./recipe-dialog";
import { baseText, progressText, recipeLayers, usedBy } from "./recipe-view";
import type { RecipeControl } from "./use-recipe";

interface OwnImagesProps {
  layers: Layer[];
  images: Image[];
  control: RecipeControl;
  /** `image` is empty when the user chose none. */
  onCreateDevice: (layer: Layer, image: string) => void;
}

/** "Your own images": the layers made from recipes, and the recipes themselves (ADR 0033). */
export function OwnImages({ layers, images, control, onCreateDevice }: OwnImagesProps) {
  const toast = useToast();
  const [question, setQuestion] = React.useState<Question | null>(null);
  const made = recipeLayers(layers);

  const ask = (layer: Layer) =>
    setQuestion({
      title: `Delete ${layer.name}?`,
      text: "The built image is deleted. Your recipe folder stays.",
      action: "Delete",
      run: () => api.deleteLayer(layer.id).catch((cause) => toast(errorMessage(cause), "error")),
    });

  return (
    <section aria-label="Your own images" className="mt-9">
      <div className="flex flex-wrap items-end justify-between gap-x-4 gap-y-3 pb-4">
        <div>
          <h2 className="lx-heading-fade text-[20px] leading-7 font-semibold tracking-[-0.02em]">Your own images</h2>
          <p className="mt-0.5 text-[13px] text-text-2">Your apps, files and settings over an Android image, from a folder with recipe.json</p>
        </div>
        <div className="flex shrink-0 gap-2">
          <Button size="sm" variant="secondary" onClick={() => void control.open(true)}>
            <FilePlus /> New recipe…
          </Button>
          <Button size="sm" variant="secondary" onClick={() => void control.open(false)}>
            <FolderOpen /> Open recipe…
          </Button>
        </div>
      </div>
      {control.recipe?.building && (
        <button type="button" onClick={control.show} className="lx-panel mb-3 w-full cursor-pointer rounded-[16px] px-5 py-3 text-left text-[13px] break-words text-text-2 hover:border-white/25 focus-visible:shadow-glow focus-visible:outline-none">
          <span className="font-medium text-foreground">Building</span> from {control.recipe.folder} · {progressText(control.recipe.building.progress)}
        </button>
      )}
      {made.length === 0 ? (
        <p className="rounded-[18px] border-2 border-dashed border-brand-400/30 bg-canvas/40 px-5 py-6 text-center text-[13px] text-text-2">None built yet. “New recipe…” writes an example into an empty folder.</p>
      ) : (
        <Built layers={made} images={images} onCreateDevice={onCreateDevice} onDelete={ask} />
      )}
      <RecipeDialog control={control} images={images} onCreateDevice={onCreateDevice} />
      {question && <ConfirmDialog question={question} onClose={() => setQuestion(null)} />}
    </section>
  );
}

function Built({ layers, images, onCreateDevice, onDelete }: { layers: Layer[]; images: Image[]; onCreateDevice: OwnImagesProps["onCreateDevice"]; onDelete: (layer: Layer) => void }) {
  return (
    <ul className="flex flex-col gap-3">
      {layers.map((layer) => (
        <li key={layer.id} className="lx-panel flex flex-wrap items-center gap-x-4 gap-y-2 rounded-[18px] px-5 py-3.5">
          <HueIcon hue="violet">
            <Package />
          </HueIcon>
          <div className="min-w-[200px] flex-1">
            <h3 title={layer.name} className="truncate text-[14px] font-semibold">{layer.name}</h3>
            <p className="mt-0.5 text-[12px] leading-snug text-text-2 tabular-nums">
              {baseText(layer, images)} · {date(layer.added_at_ms)} · {bytes(layer.size_bytes)} · {usedBy(layer.devices)}
            </p>
          </div>
          <Button size="sm" variant="secondary" onClick={() => onCreateDevice(layer, "")}>
            <Smartphone /> Create a device
          </Button>
          <Button size="icon-sm" variant="ghost" aria-label="Delete" title="Delete" onClick={() => onDelete(layer)}>
            <Trash2 />
          </Button>
        </li>
      ))}
    </ul>
  );
}
