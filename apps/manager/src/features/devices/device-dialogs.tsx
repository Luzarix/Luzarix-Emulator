// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, type Device } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input } from "@/shared/ui/field";

export function RenameDialog({ device, onClose, onRenamed }: { device: Device | null; onClose: () => void; onRenamed: (device: Device) => void }) {
  const [name, setName] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  React.useEffect(() => {
    setName(device?.name ?? "");
    setError(null);
  }, [device]);
  const save = async () => {
    if (!device) return;
    try {
      onRenamed(await api.renameDevice(device.id, name));
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };
  return (
    <Dialog
      open={device !== null}
      onOpenChange={(open) => !open && onClose()}
      title="Rename device"
      className="w-[min(420px,92vw)]"
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={save} disabled={!name.trim()}>
            Save
          </Button>
        </>
      }
    >
      <Field label="Name">
        <Input value={name} maxLength={48} autoFocus onChange={(event) => setName(event.target.value)} onKeyDown={(event) => event.key === "Enter" && name.trim() && save()} />
      </Field>
    </Dialog>
  );
}

export function DeleteDialog({ device, onClose, onDelete }: { device: Device | null; onClose: () => void; onDelete: (device: Device) => void }) {
  return (
    <Dialog
      open={device !== null}
      onOpenChange={(open) => !open && onClose()}
      title={`Delete ${device?.name ?? ""}?`}
      className="w-[min(460px,92vw)]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="destructive" onClick={() => device && (onClose(), onDelete(device))}>
            Delete device
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-relaxed text-text-2">The device&apos;s disk, apps and data are deleted for good. This cannot be undone.</p>
    </Dialog>
  );
}

/** The same for several at once. */
export function DeleteSeveralDialog({ devices, onClose, onDelete }: { devices: Device[] | null; onClose: () => void; onDelete: (devices: Device[]) => void }) {
  const count = devices?.length ?? 0;
  const what = count === 1 ? "1 device" : `${count} devices`;
  return (
    <Dialog
      open={devices !== null}
      onOpenChange={(open) => !open && onClose()}
      title={`Delete ${what}?`}
      className="w-[min(460px,92vw)]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="destructive" onClick={() => devices && (onClose(), onDelete(devices))}>
            Delete {what}
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-relaxed text-text-2">Their disks, apps and data are deleted for good. This cannot be undone.</p>
      <ul className="mt-3 max-h-40 divide-y divide-white/[0.07] overflow-y-auto rounded-[14px] border border-white/[0.1] bg-ink/35 text-[13px]">
        {devices?.map((device) => (
          <li key={device.id} className="truncate px-3.5 py-2">
            {device.name}
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
