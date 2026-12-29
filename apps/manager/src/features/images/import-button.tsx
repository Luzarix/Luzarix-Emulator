// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Archive, ChevronDown, FolderInput, Import } from "lucide-react";
import { api, errorMessage, events, type Image, type ImportProgress } from "@/shared/lib/ipc";
import { Button, type ButtonProps } from "@/shared/ui/button";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/shared/ui/menu";
import { Stage } from "@/shared/ui/progress";
import { useToast } from "@/shared/ui/toaster";
import { BaseDialog } from "./base-dialog";

const STAGES: Record<ImportProgress["stage"], string> = {
  unpack: "Unpacking",
  check: "Checking the image",
  copy: "Copying",
  index: "Indexing the files",
  boot: "Test boot on a throwaway device",
};

/** Brings in the user's own Android build for the virtio / Cuttlefish board — an image folder, a folder of
 *  Cuttlefish images or their archive — or a system image alone over an installed one. The service copies it and boots
 *  it once to tell whether it works here; the list refreshes from the service's `image.added`. */
function useImport() {
  const toast = useToast();
  const [busy, setBusy] = React.useState(false);
  const [progress, setProgress] = React.useState<ImportProgress | null>(null);
  // A system image the service wants a base for.
  const [alone, setAlone] = React.useState<string | null>(null);

  React.useEffect(() => {
    const stop = events.importProgress(setProgress);
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  const run = async (folder: boolean) => {
    const path = await api.pickImage(folder);
    if (path) await bring(path);
  };

  const bring = async (path: string, base?: string) => {
    setAlone(null);
    setBusy(true);
    setProgress(null);
    try {
      const image = await api.importImage(path, base);
      if (!image) return setAlone(path);
      toast(image.check && !image.check.boots ? `Imported, but it did not boot: ${image.check.error ?? ""}` : `Android ${image.android} imported`,
        image.check && !image.check.boots ? "error" : undefined);
    } catch (cause) {
      toast(errorMessage(cause), "error");
    } finally {
      setBusy(false);
    }
  };

  return { busy, progress, alone, run, bring, leave: () => setAlone(null) };
}

/** "Import": one button, the kind of source behind it; its progress takes its place. */
export function ImportButton({ images, variant }: { images: Image[]; variant: ButtonProps["variant"] }) {
  const { busy, progress, alone, run, bring, leave } = useImport();
  return (
    <>
      {busy ? (
        <Stage
          text={progress ? `${STAGES[progress.stage]} · ${progress.percent}%` : "Starting…"}
          percent={progress && progress.stage !== "boot" ? progress.percent : null}
          className="h-10 w-[260px] justify-center gap-1.5"
        />
      ) : (
        <Menu>
          <MenuTrigger asChild>
            <Button variant={variant}>
              <Import /> Import image <ChevronDown />
            </Button>
          </MenuTrigger>
          <MenuContent align="end">
            <MenuItem onSelect={() => void run(true)}>
              <FolderInput /> Import folder…
            </MenuItem>
            <MenuItem onSelect={() => void run(false)}>
              <Archive /> Import file…
            </MenuItem>
          </MenuContent>
        </Menu>
      )}
      {alone && <BaseDialog path={alone} images={images} onClose={leave} onChoose={(base) => void bring(alone, base)} />}
    </>
  );
}
