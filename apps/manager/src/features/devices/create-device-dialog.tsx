// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Device, Graphics } from "@/shared/lib/ipc";
import { memory } from "@/shared/lib/format";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Disclosure } from "@/shared/ui/disclosure";
import { Field, Input, Select } from "@/shared/ui/field";
import { SwitchRow } from "@/shared/ui/switch";
import { LIMITS } from "../google/google";
import { GraphicsField, graphicsWord } from "../device-settings/graphics-field";
import { NamedField } from "../device-settings/group";
import { CpuField, MemoryField, ScreenField } from "../device-settings/hardware-fields";
import { Connection, NetworkFields } from "../device-settings/network-fields";
import { POWER, presetOf } from "../device-settings/presets";
import { AppsField } from "../device-settings/apps-field";
import { RootField } from "../device-settings/root-field";
import { ProxyField } from "../proxies/proxy-field";
import { useProxies } from "../proxies/proxies-provider";
import { throughOf } from "../time-zone/automatic";
import { TimeZoneField } from "../time-zone/time-zone-field";
import { DeviceDrawing } from "./device-drawing";
import { OwnImageChoice } from "./own-image-choice";
import { PreparedChoiceField } from "./prepared-choice";
import { UsageChoice } from "./usage-choice";
import { STANDARD_PROFILE, useDeviceDraft, type DeviceDraftControl, type DeviceStart, type DraftSource } from "./use-device-draft";

export type { DeviceStart };

interface CreateDeviceDialogProps extends DraftSource {
  onOpenChange: (open: boolean) => void;
  onCreated: (device: Device) => void;
}

/** A new device: what it is for, its screen and network in sight, the rest under "More options". Its wallpaper is a
 *  random one of the image's set, chosen by the manager. */
export function CreateDeviceDialog({ onOpenChange, onCreated, ...source }: CreateDeviceDialogProps) {
  const draft = useDeviceDraft(source);
  const ready = !draft.saving && !draft.network.unfinished && draft.image !== "" && draft.name.trim() !== "";
  const submit = async () => {
    const device = ready && (await draft.submit());
    if (!device) return;
    onCreated(device);
    onOpenChange(false);
  };
  return (
    <Dialog
      open={source.open}
      onOpenChange={onOpenChange}
      title="New device"
      description="An Android phone of its own: own disk, identity, network and look."
      className="h-[min(730px,94vh)] w-[min(1040px,94vw)]"
      aside={<DeviceDrawing draft={draft} />}
      notice={draft.error && <Alert tone="danger">{draft.error}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button onClick={() => void submit()} disabled={!ready}>
            {draft.saving ? "Creating…" : "Create device"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <NameAndImage draft={draft} onEnter={() => void submit()} />
        <UsageChoice profiles={draft.profiles} standard={STANDARD_PROFILE} value={draft.usage} onChoose={draft.chooseUsage} />
        <ScreenField
          value={presetOf(draft.screen)?.value ?? "custom"}
          custom={draft.custom ? `${draft.custom.width} × ${draft.custom.height}` : undefined}
          onChange={draft.chooseScreen}
        />
        <NetworkChoice draft={draft} />
        {draft.google.offered && (
          <SwitchRow
            label="Google services"
            hint={draft.google.fits ? `${LIMITS[0]} Takes 4 cores and 4 GB of memory.` : "Your package does not fit this image (another Android version or architecture)."}
            disabled={!draft.google.fits}
            checked={draft.google.on}
            onChange={draft.google.choose}
          />
        )}
        <MoreOptions draft={draft} />
      </div>
    </Dialog>
  );
}

function NameAndImage({ draft, onEnter }: { draft: DeviceDraftControl; onEnter: () => void }) {
  const { images } = draft;
  return (
    <>
      <div className="grid grid-cols-2 gap-4">
        <Field label="Name">
          <Input value={draft.name} maxLength={48} onChange={(event) => draft.setName(event.target.value)} onKeyDown={(event) => event.key === "Enter" && onEnter()} autoFocus />
        </Field>
        <Field label="Android image">
          <Select value={draft.image} disabled={images.length <= 1} onChange={(event) => draft.setImage(event.target.value)}>
            {images.length === 0 && <option value="">No images installed</option>}
            {images.map((item) => (
              <option key={item.id} value={item.id}>
                {`Android ${item.android} · ${item.arch} · ${item.version}`}
              </option>
            ))}
          </Select>
        </Field>
      </div>
      <OwnImageChoice layers={draft.own.layers} value={draft.own.value} onChange={draft.own.choose} />
    </>
  );
}

function NetworkChoice({ draft: { network, countries, timeZone, setTimeZone } }: { draft: DeviceDraftControl }) {
  const { supported, find, checks } = useProxies();
  return (
    <>
      <Connection>
        <NetworkFields
          mode={network.mode}
          country={network.country}
          operator={network.operator}
          generation={network.generation}
          countries={countries}
          onMode={(value) => network.setMode(value as typeof network.mode)}
          onCountry={network.chooseCountry}
          onOperator={network.setOperator}
          onGeneration={network.setGeneration}
        />
        {supported && network.mode !== "none" && (
          <ProxyField
            value={network.proxy ? { way: "listed", id: network.proxy } : { way: "direct" }}
            onChange={(way) => network.setProxy(way.way === "listed" ? way.id : "")}
            onUnfinished={network.setUnfinished}
          />
        )}
      </Connection>
      {/* A service without the list of proxies is older than the choice of a time zone. */}
      {supported && <TimeZoneField value={timeZone} through={throughOf(network.chosen(), find, checks.checking)} onChange={setTimeZone} />}
    </>
  );
}

/** The word for a power mode; the profile's own when none is chosen. */
const powerWord = (draft: DeviceDraftControl) => POWER.find((item) => item.value === (draft.powerMode || draft.standard?.power_mode))?.label;

function MoreOptions({ draft }: { draft: DeviceDraftControl }) {
  const { automatic } = draft;
  const cpus = draft.cpus ?? automatic.cpus;
  const size = draft.memoryMib ?? automatic.memory_mib;
  const summary = [`${graphicsWord(draft.graphics)} graphics`, cpus && `${cpus} cores`, size && memory(size), powerWord(draft)].filter(Boolean).join(" · ");
  return (
    <Disclosure label="More options" summary={summary}>
      <GraphicsField value={draft.graphics} host={draft.host} onChange={(value) => draft.setGraphics(value as Graphics)} />
      <CpuField value={draft.cpus} standard={automatic.cpus ?? "profile"} standardWord="Automatic" limit={draft.cpuLimit} onChange={draft.setCpus} />
      <MemoryField value={draft.memoryMib} standard={automatic.memory_mib ?? "profile"} standardWord="Automatic" onChange={draft.setMemoryMib} />
      {draft.profiles.length > 0 && (
        <NamedField
          label="Power mode"
          hint="How far the drawing rate may drop while nobody watches the device."
          value={draft.powerMode}
          standard={draft.standard?.power_mode}
          options={POWER}
          onChange={draft.setPowerMode}
        />
      )}
      <AppsField offered={draft.apps.offered} picked={draft.apps.picked} onChange={draft.apps.choose} />
      <RootField supported={draft.root.supported} on={!draft.root.off} onChange={(on) => draft.root.setOff(!on)} />
      <PreparedChoiceField choice={draft.prepared.choice} checked={draft.prepared.on} onChange={draft.prepared.set} />
    </Disclosure>
  );
}
