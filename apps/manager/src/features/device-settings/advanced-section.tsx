// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { FileDown, FileUp, TriangleAlert } from "lucide-react";
import { api, errorMessage } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { useToast } from "@/shared/ui/toaster";
import { JsonEditor } from "./json-editor";
import { fileName, portable } from "./portable";
import type { DeviceSettings } from "./use-device-settings";

/** The whole configuration as text, and the file to keep or share it. */
export function AdvancedSection({ settings, device }: { settings: DeviceSettings; device: string }) {
  const toast = useToast();
  const { draft, refusal } = settings;
  if (!draft) return null;
  const { omitted } = portable(draft.config);

  const save = async () => {
    try {
      const file = portable(draft.config);
      if (await api.saveConfigFile(fileName(device), file.text)) {
        toast(file.omitted.length ? `Saved without ${file.omitted.join(" and ")}` : "Configuration saved");
      }
    } catch (cause) {
      toast(errorMessage(cause), "error");
    }
  };
  // The loaded file replaces the draft only; the device changes when the user saves.
  const load = async () => {
    try {
      const text = await api.loadConfigFile();
      if (text !== null) settings.write(text);
    } catch (cause) {
      toast(errorMessage(cause), "error");
    }
  };

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="secondary" onClick={load}>
          <FileUp /> Load from file
        </Button>
        <Button size="sm" variant="secondary" disabled={draft.error !== null} onClick={save}>
          <FileDown /> Save to file
        </Button>
        {omitted.length > 0 && <span className="text-[12px] text-text-3">The file leaves out {omitted.join(" and ")}.</span>}
      </div>
      <JsonEditor value={draft.text} onChange={settings.write} marked={draft.error?.line ?? refusal?.line ?? null} />
      {draft.error && (
        <p role="alert" className="text-[13px] text-danger-text">
          {draft.error.line ? `Line ${draft.error.line}: ` : ""}
          {draft.error.message}
        </p>
      )}
      <p className="flex items-start gap-2 text-[12px] leading-snug text-text-2">
        <TriangleAlert aria-hidden className="mt-px size-3.5 shrink-0 text-warning" />
        <span>
          <span className="text-warning">kernel.extra_cmdline and androidboot.* properties can keep Android from starting</span>: change them only if you know them.
        </span>
      </p>
    </>
  );
}
