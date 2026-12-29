// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { FolderOpen, RotateCcw, SlidersHorizontal } from "lucide-react";
import { api, errorMessage, type Overview, type Settings } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { Input } from "@/shared/ui/field";
import { Panel } from "@/shared/ui/panel";
import { SwitchRow } from "@/shared/ui/switch";
import { useToast } from "@/shared/ui/toaster";
import type { Library } from "../devices/use-library";

/** The manager's own settings. A switch works at once; the images folder waits for "Save", as the service starts anew with it. */
function useSettings(library: Library, saved: Settings) {
  const toast = useToast();
  const [shown, setShown] = React.useState(saved);
  const asked = React.useRef(0);
  const kept = JSON.stringify(saved);
  // By its content: the library reads the same settings again and again. The answer to one switch must not turn back
  // another that was pressed meanwhile: only the last answer counts.
  React.useEffect(() => {
    if (asked.current === 0) setShown(JSON.parse(kept) as Settings);
  }, [kept]);
  const [standard, setStandard] = React.useState<Settings | null>(null);
  React.useEffect(() => void api.defaultSettings().then(setStandard, () => setStandard(null)), []);

  const save = async (next: Settings, done?: string) => {
    setShown(next);
    asked.current += 1;
    try {
      const answer = await api.saveSettings(next).finally(() => (asked.current -= 1));
      library.change(answer);
      if (done) toast(done);
    } catch (cause) {
      setShown(saved);
      toast(errorMessage(cause), "error");
    }
  };
  return { shown, save, standard: standard && JSON.stringify(standard) !== kept ? standard : null };
}

/** Where images and devices are, and what the manager does by itself. */
export function GeneralCard({ library, overview }: { library: Library; overview: Overview }) {
  const { shown, save, standard } = useSettings(library, overview.settings);
  return (
    <Panel
      icon={<SlidersHorizontal />}
      title="Folders and behaviour"
      className="animate-rise"
      action={
        standard && (
          <Button size="sm" variant="ghost" className="-mr-2" onClick={() => void save(standard, "The default settings are back")}>
            <RotateCcw /> Defaults
          </Button>
        )
      }
    >
      <ImagesFolder key={overview.settings.images_dir} saved={overview.settings.images_dir} used={overview.images_dir} onSave={(folder) => save({ ...shown, images_dir: folder }, "Images folder saved")} />
      <Folder label="Data folder" hint="Devices live here; their disks grow with use." path={overview.data_dir}>
        <code className="block truncate rounded-[12px] border border-white/[0.08] bg-white/[0.03] px-3.5 font-mono text-[13px] leading-[38px] text-text-2 select-text" title={overview.data_dir}>
          {overview.data_dir}
        </code>
      </Folder>
      <div className="flex flex-col gap-4 border-t border-white/[0.08] pt-5">
        <SwitchRow
          label="Stop the devices I started when the manager closes"
          hint="Devices started by other programs keep running in the emulator service."
          checked={shown.stop_on_exit}
          onChange={(on) => void save({ ...shown, stop_on_exit: on })}
        />
        <SwitchRow
          label="Share the clipboard with devices"
          hint="Text copied in a device’s window reaches this computer; Ctrl+V takes this computer’s text to the device. Passwords stay."
          checked={shown.share_clipboard}
          onChange={(on) => void save({ ...shown, share_clipboard: on })}
        />
      </div>
    </Panel>
  );
}

function ImagesFolder({ saved, used, onSave }: { saved: string; used: string; onSave: (folder: string) => Promise<void> }) {
  const [folder, setFolder] = React.useState(saved);
  const [saving, setSaving] = React.useState(false);
  const changed = folder.trim() !== saved;
  const submit = async () => {
    setSaving(true);
    await onSave(folder.trim());
    setSaving(false);
  };
  return (
    <Folder
      label="Images folder"
      hint="Installed Android images, one folder each. Leave empty for the default folder."
      path={used}
      action={
        changed && (
          <Button className="min-w-[92px]" disabled={saving} onClick={() => void submit()}>
            {saving ? "Saving…" : "Save"}
          </Button>
        )
      }
    >
      <Input
        aria-label="Images folder"
        className="font-mono text-[13px]"
        value={folder}
        placeholder={used}
        onChange={(event) => setFolder(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && changed && !saving) void submit();
          if (event.key === "Escape") setFolder(saved);
        }}
      />
    </Folder>
  );
}

/** A folder: its name, where it is, and the button that opens it, or what is to be done with it now. */
function Folder({ label, hint, path, action, children }: { label: string; hint: string; path: string; action?: React.ReactNode; children: React.ReactNode }) {
  const toast = useToast();
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-2">
      <span className="text-[13px] font-medium">{label}</span>
      <div className="flex items-center gap-2">
        <div className="min-w-0 flex-1">{children}</div>
        {action || (
          <Button variant="secondary" className="min-w-[92px] px-4 text-[13px]" onClick={() => api.openFolder(path).catch((cause) => toast(errorMessage(cause), "error"))}>
            <FolderOpen /> Open
          </Button>
        )}
      </div>
      <span className="text-[12px] leading-snug text-text-3">{hint}</span>
    </div>
  );
}
