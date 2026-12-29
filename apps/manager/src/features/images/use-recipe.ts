// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage, events, type Layer } from "@/shared/lib/ipc";
import { useToast } from "@/shared/ui/toaster";
import type { Library } from "../devices/use-library";
import { recipes, type RecipeError, type RecipeReport } from "./recipe-ipc";
import type { BuildProgress } from "./recipe-view";

/** The recipe that is open. */
export interface OpenRecipe {
  folder: string;
  /** Empty: the image the recipe names. */
  image: string;
  /** Empty: the recipe's own name. */
  name: string;
  report: RecipeReport | null;
  error: string | null;
  checking: boolean;
  /** Set while the layer is built. */
  building: { progress: BuildProgress | null } | null;
  built: Layer | null;
}

type Update = (folder: string, change: Partial<OpenRecipe>) => void;

const opened = (folder: string): OpenRecipe => ({ folder, image: "", name: "", report: null, error: null, checking: true, building: null, built: null });

/** "Build" and its "Cancel" for the open recipe. */
function buildActions(recipe: OpenRecipe | null, update: Update, refresh: () => Promise<void>, toast: ReturnType<typeof useToast>) {
  const build = async () => {
    if (!recipe) return;
    const { folder, name, image } = recipe;
    update(folder, { building: { progress: null }, error: null });
    try {
      const built = await recipes.build(folder, name.trim() || null, image || null);
      update(folder, { building: null, built });
      toast(`Your image “${built.name}” is built`);
    } catch (cause) {
      const error = cause as RecipeError;
      const text = error.kind === "cancelled" ? null : [error.message, error.detail].filter(Boolean).join("\n");
      update(folder, { building: null, error: text });
      // The dialog may be hidden by now.
      if (text) toast(`Your image was not built: ${error.message}`, "error");
    } finally {
      void refresh();
    }
  };

  const cancel = () => {
    // Refused when the build already ended; nothing to say then.
    if (recipe) recipes.cancel(recipe.folder).catch(() => {});
  };

  return { build, cancel };
}

/** The open recipe and its build. Lives with the window, not the page, so that a build goes on behind another page. */
export function useRecipe(library: Library) {
  const { refresh } = library;
  const toast = useToast();
  const [recipe, setRecipe] = React.useState<OpenRecipe | null>(null);
  const [visible, setVisible] = React.useState(false);

  // An answer about a folder that is no longer open is dropped.
  const update = React.useCallback<Update>((folder, change) => {
    setRecipe((current) => (current?.folder === folder ? { ...current, ...change } : current));
  }, []);

  React.useEffect(() => {
    const listening = events.layerProgress(({ path, stage, percent }) =>
      setRecipe((current) => (current?.building && current.folder === path ? { ...current, building: { progress: { stage, percent } } } : current)),
    );
    return () => void listening.then((stop) => stop());
  }, []);

  const check = React.useCallback(
    async (folder: string, image: string) => {
      update(folder, { image, checking: true, error: null, built: null });
      try {
        update(folder, { report: await recipes.check(folder, image || null), checking: false });
      } catch (cause) {
        update(folder, { report: null, error: errorMessage(cause), checking: false });
      }
    },
    [update],
  );

  /** "New recipe…" and "Open recipe…". While a build runs, they show it instead. */
  const open = async (fresh: boolean) => {
    if (recipe?.building) return setVisible(true);
    try {
      const folder = await recipes.pickFolder(fresh);
      if (!folder) return;
      if (fresh) await recipes.create(folder);
      setRecipe(opened(folder));
      setVisible(true);
      await check(folder, "");
    } catch (cause) {
      toast(errorMessage(cause), "error");
    }
  };

  const { build, cancel } = buildActions(recipe, update, refresh, toast);

  const rename = (name: string) => recipe && update(recipe.folder, { name });

  return { recipe, visible, show: () => setVisible(true), hide: () => setVisible(false), open, check, build, cancel, rename };
}

export type RecipeControl = ReturnType<typeof useRecipe>;
