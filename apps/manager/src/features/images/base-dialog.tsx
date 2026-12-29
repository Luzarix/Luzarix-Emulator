// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { Image } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Select } from "@/shared/ui/field";
import { baseCandidates } from "./own-system";

interface BaseDialogProps {
  /** The system image the user chose. */
  path: string;
  images: Image[];
  onClose: () => void;
  onChoose: (base: string) => void;
}

/** A system image alone needs an installed image: its kernel, drivers and board settings are used. */
export function BaseDialog({ path, images, onClose, onChoose }: BaseDialogProps) {
  const candidates = baseCandidates(images);
  const [chosen, setChosen] = React.useState(candidates.length === 1 ? candidates[0].id : "");
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title="Which image does it go over?"
      description="This file is a system image alone. The kernel, drivers and board settings come from an installed image."
      className="w-[min(500px,94vw)]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={!chosen} onClick={() => onChoose(chosen)}>
            Import
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="font-mono text-[12px] break-all text-text-2">{path}</p>
        {candidates.length === 0 ? (
          <Alert tone="warning">No installed image can give its board. Download or import a whole Android build first.</Alert>
        ) : (
          <Field label="Installed image" hint="It cannot be deleted while an image made of it is there.">
            <Select value={chosen} onChange={(event) => setChosen(event.target.value)}>
              {!chosen && <option value="">Choose…</option>}
              {candidates.map((image) => (
                <option key={image.id} value={image.id}>
                  Android {image.android} · {image.id} {image.version}
                </option>
              ))}
            </Select>
          </Field>
        )}
      </div>
    </Dialog>
  );
}
