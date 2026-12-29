// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { FolderOpen } from "lucide-react";
import { api, type Layer, type Overview } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { PageBody } from "@/shared/ui/page-body";
import { PageHead } from "@/shared/ui/page-head";
import { ImageCard } from "./image-card";
import { ImportButton } from "./import-button";
import { OwnImages } from "./own-images";
import type { PrepareControl } from "./use-prepare";
import type { RecipeControl } from "./use-recipe";

interface ImagesPageProps {
  overview: Overview | null;
  prepare: PrepareControl;
  recipe: RecipeControl;
  onCreateDevice: (layer: Layer, image: string) => void;
}

/** Installed Android images (folders with a pack manifest in the images folder), and the user's own over them. */
export function ImagesPage({ overview, prepare, recipe, onCreateDevice }: ImagesPageProps) {
  if (!overview) return null;
  const images = overview.images;
  return (
    <section className="flex h-full flex-col">
      <PageHead
        title="Images"
        action={
          <>
            <Button variant="ghost" onClick={() => api.openFolder(overview.images_dir)}>
              <FolderOpen /> Images folder
            </Button>
            <ImportButton images={images} variant="primary" />
          </>
        }
      >
        Android builds devices are created from
      </PageHead>
      <PageBody>
        {images.length === 0 ? (
          <div className="rounded-[22px] border-2 border-dashed border-brand-400/35 bg-canvas/40 px-6 py-10 text-center text-[13px] leading-relaxed text-text-2">
            <p className="text-[16px] font-semibold text-foreground">No image installed yet</p>
            <p className="mt-1">Download one on the Devices page, or import your own Android build here.</p>
            <p className="mt-3 font-mono text-[12px] break-all text-text-3">{overview.images_dir}</p>
          </div>
        ) : (
          <ul className="flex flex-col gap-4">
            {images.map((image, index) => (
              <ImageCard key={image.id} image={image} newest={index === 0 && images.length > 1} canPrepare={overview.prepare} prepare={prepare} />
            ))}
          </ul>
        )}
        <OwnImages layers={overview.layers} images={images} control={recipe} onCreateDevice={onCreateDevice} />
      </PageBody>
    </section>
  );
}
