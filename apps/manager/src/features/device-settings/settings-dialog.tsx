// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { Device, Image } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Segmented } from "@/shared/ui/segmented";
import { useToast } from "@/shared/ui/toaster";
import { useProxies } from "../proxies/proxies-provider";
import { AdvancedSection } from "./advanced-section";
import { NetworkSection } from "./network-section";
import { member } from "./draft";
import { canSwitchRoot, optionalApps } from "./usage";
import { GraphicsSection, HardwareSection, LookSection, PowerSection } from "./sections";
import { useVideoHint } from "./use-video-hint";
import { useDeviceSettings, type DeviceSettings, type Refusal } from "./use-device-settings";

const SECTIONS = [
  { value: "hardware", label: "Hardware" },
  { value: "graphics", label: "Graphics" },
  { value: "network", label: "Network" },
  { value: "look", label: "Look" },
  { value: "power", label: "Power" },
  { value: "advanced", label: "Advanced" },
] as const;

type Section = (typeof SECTIONS)[number]["value"];

interface SettingsDialogProps {
  /** The device being configured; `null`: the dialog is closed. */
  device: Device | null;
  images: Image[];
  onClose: () => void;
  onSaved: () => void;
}

/** Every setting of a device after its creation. Saving needs it stopped, but for its proxy; it is never stopped from here. */
export function SettingsDialog({ device, images, onClose, onSaved }: SettingsDialogProps) {
  const settings = useDeviceSettings(device?.id ?? null);
  const [section, setSection] = React.useState<Section>("hardware");
  const toast = useToast();
  React.useEffect(() => setSection("hardware"), [device?.id]);
  const { supported } = useProxies();
  const stopped = device?.status.state === "stopped";
  // The proxy alone reaches a device that is on (ADR 0049); an older service refuses that.
  const live = supported && (device?.status.state === "running" || device?.status.state === "booting");
  const video = useVideoHint(device?.status.state === "running" ? device.id : null);

  const save = async () => {
    const result = await settings.save();
    if (result === true) {
      toast(stopped ? "Settings saved" : `${device?.name ?? "The device"} has changed its connection`);
      onSaved();
      onClose();
    } else if (result.member) {
      setSection("advanced");
    }
  };

  return (
    <Dialog
      open={device !== null}
      onOpenChange={(open) => !open && onClose()}
      title={`${device?.name ?? "Device"} — settings`}
      description={
        stopped
          ? "Changes apply at the next start."
          : live
            ? "The device is on: its proxy can be changed now, everything else once it is stopped."
            : "The device is on. Stop it to save; changes apply at the next start."
      }
      className="h-[min(610px,94vh)] w-[min(900px,94vw)]"
      head={<Segmented label="Settings of" value={section} onChange={setSection} options={[...SECTIONS]} />}
      notice={settings.refusal && <RefusalNote refusal={settings.refusal} />}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={save} disabled={!(stopped || (live && settings.proxyOnly)) || !settings.changed || settings.saving || settings.draft?.error != null}>
            Save
          </Button>
        </>
      }
    >
      {device && (
        <div key={section} className="flex min-h-full animate-fade-in flex-col gap-5">
          <SectionBody section={section} settings={settings} device={device} images={images} video={video} />
        </div>
      )}
    </Dialog>
  );
}

function RefusalNote({ refusal }: { refusal: Refusal }) {
  return (
    <Alert tone="danger">
      {plain(refusal.message)}
      {refusal.member && ` — at "${refusal.member}"${refusal.line ? `, line ${refusal.line}` : ""}`}
    </Alert>
  );
}

interface SectionBodyProps {
  section: Section;
  settings: DeviceSettings;
  device: Device;
  images: Image[];
  video?: string;
}

function SectionBody({ section, settings, device, images, video }: SectionBodyProps) {
  const { draft, defaults, change } = settings;
  if (!draft) return settings.refusal ? null : <div className="lx-skeleton h-40 rounded-xl" />;
  if (section === "advanced") return <AdvancedSection settings={settings} device={device.name} />;
  if (draft.error) {
    return <Alert tone="warning">The text in Advanced is not valid JSON. Correct it there to use the form.</Alert>;
  }
  const props = { config: draft.config, defaults, change };
  const image = images.find((item) => item.id === (member(draft.config, "image.id") ?? device.image));
  switch (section) {
    case "hardware":
      return <HardwareSection {...props} rootSwitch={canSwitchRoot(image)} />;
    case "graphics":
      return <GraphicsSection {...props} host={settings.host} video={video} />;
    case "network":
      return <NetworkSection {...props} countries={settings.countries} on={device.status.state !== "stopped"} />;
    case "look":
      return <LookSection {...props} wallpapers={image?.wallpapers ?? []} apps={optionalApps(image)} />;
    case "power":
      return <PowerSection {...props} />;
  }
}
