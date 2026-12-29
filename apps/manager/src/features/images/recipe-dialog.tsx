// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { FolderOpen, Hammer, RefreshCw, Smartphone } from "lucide-react";
import { api, type Image, type Layer } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input, Select } from "@/shared/ui/field";
import { Stage } from "@/shared/ui/progress";
import { Working } from "@/shared/ui/working";
import { RecipeReportView } from "./recipe-report";
import { progressText } from "./recipe-view";
import type { OpenRecipe, RecipeControl } from "./use-recipe";

interface RecipeDialogProps {
  control: RecipeControl;
  images: Image[];
  onCreateDevice: (layer: Layer, image: string) => void;
}

/** The open recipe: its report, the build with its progress, and a device made from the result. */
export function RecipeDialog({ control, images, onCreateDevice }: RecipeDialogProps) {
  const { recipe } = control;
  if (!recipe || !control.visible) return null;
  const locked = recipe.building !== null || recipe.checking;
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && control.hide()}
      title="Your own image"
      description={recipe.folder}
      className="w-[min(640px,94vw)]"
      notice={recipe.error && <Alert tone="danger" className="whitespace-pre-wrap">{plain(recipe.error)}</Alert>}
      footer={<Actions recipe={recipe} control={control} onCreateDevice={onCreateDevice} />}
    >
      <div className="flex flex-col gap-4">
        <div className="grid grid-cols-2 gap-4">
          <Field label="Name">
            <Input value={recipe.name} maxLength={64} placeholder={recipe.report?.name || "The recipe's name"} disabled={recipe.building !== null} onChange={(event) => control.rename(event.target.value)} />
          </Field>
          <Field label="For Android image">
            <Select value={recipe.image} disabled={locked} onChange={(event) => void control.check(recipe.folder, event.target.value)}>
              <option value="">The one the recipe names</option>
              {images.map((image) => (
                <option key={image.id} value={image.id}>
                  {`Android ${image.android} · ${image.arch} · ${image.version}`}
                </option>
              ))}
            </Select>
          </Field>
        </div>
        {recipe.building && <Stage text={progressText(recipe.building.progress)} percent={recipe.building.progress?.percent ?? null} className="text-[13px]" />}
        {recipe.built && <Alert tone="success">“{recipe.built.name}” is built.</Alert>}
        {recipe.checking ? <Working>Checking the recipe…</Working> : recipe.report && <RecipeReportView report={recipe.report} />}
      </div>
    </Dialog>
  );
}

function Actions({ recipe, control, onCreateDevice }: { recipe: OpenRecipe; control: RecipeControl; onCreateDevice: RecipeDialogProps["onCreateDevice"] }) {
  const buildable = recipe.report !== null && recipe.report.problems.length === 0 && !recipe.checking;
  const built = recipe.built;
  return (
    <>
      <Button variant="ghost" className="mr-auto" onClick={() => api.openFolder(recipe.folder)}>
        <FolderOpen /> Open folder
      </Button>
      {recipe.building ? (
        <Button variant="secondary" onClick={control.cancel}>
          Cancel
        </Button>
      ) : (
        <>
          <Button variant="secondary" disabled={recipe.checking} onClick={() => void control.check(recipe.folder, recipe.image)}>
            <RefreshCw /> Check again
          </Button>
          {built ? (
            <Button onClick={() => (control.hide(), onCreateDevice(built, recipe.image))}>
              <Smartphone /> Create a device with it
            </Button>
          ) : (
            <Button disabled={!buildable} onClick={() => void control.build()}>
              <Hammer /> Build
            </Button>
          )}
        </>
      )}
    </>
  );
}
