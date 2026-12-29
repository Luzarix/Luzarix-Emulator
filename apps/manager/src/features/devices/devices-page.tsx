// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Plus } from "lucide-react";
import { api, errorMessage, type Device, type Overview, type Problem } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { FilterLine } from "@/shared/ui/filter-line";
import type { Hue } from "@/shared/ui/hue";
import { PageBody } from "@/shared/ui/page-body";
import { PageHead } from "@/shared/ui/page-head";
import { SearchField } from "@/shared/ui/search-field";
import { Lamp } from "@/shared/ui/status";
import { useToast } from "@/shared/ui/toaster";
import { CreateDeviceDialog, type DeviceStart } from "./create-device-dialog";
import { SettingsDialog } from "../device-settings/settings-dialog";
import { RegistrationDialog } from "../google/registration-dialog";
import { DeviceCards } from "./device-cards";
import { DeleteDialog, RenameDialog } from "./device-dialogs";
import { groupsOf, type Group } from "./device-list";
import { NoDevices } from "./device-places";
import { keepCount } from "./last-count";
import { LoadingDevices } from "./loading-devices";
import { hypervisorProblem, problemText, warnedProblems } from "./readiness";
import { countDevices } from "./summary";
import { HypervisorCard } from "../hypervisor/hypervisor-card";
import { FirstRunCard } from "../first-run/first-run-card";
import type { FirstRunControl } from "../first-run/use-first-run";
import { useIdle } from "./use-idle";
import type { Library } from "./use-library";
import { useNarrowing, type Narrowing } from "./use-narrowing";

/** How long a deleted device takes to leave (`animate-leave`). */
const LEAVE_MS = 180;

/** Every device of the library as cards, and the dialogs that change the list. */
interface DevicesPageProps {
  library: Library;
  firstRun: FirstRunControl;
  onOpenSettings: () => void;
  onOpenImages: () => void;
  /** Set: the create dialog opens with it. */
  start: DeviceStart | null;
  onStarted: () => void;
}

export function DevicesPage({ library, firstRun, onOpenSettings, onOpenImages, start, onStarted }: DevicesPageProps) {
  const { overview, change } = library;
  const [creating, setCreating] = React.useState(false);
  const [configuring, setConfiguring] = React.useState<string | null>(null);
  const [renaming, setRenaming] = React.useState<Device | null>(null);
  const [deleting, setDeleting] = React.useState<Device | null>(null);
  const [registering, setRegistering] = React.useState<Device | null>(null);
  const { leaving, drop, remove } = useRemoval(change);
  const narrowing = useNarrowing(overview?.devices ?? [], overview?.images ?? []);
  const idle = useIdle((overview?.devices ?? []).filter((device) => device.status.state === "running").map((device) => device.id));
  const count = overview?.devices.length;
  React.useEffect(() => void (count !== undefined && keepCount(window.localStorage, count)), [count]);
  if (!overview) return <LoadingDevices />;
  const { devices, images } = overview;
  // While the first run offers what is missing, its card says it instead of the warning and the empty state.
  const warned = warnedProblems(overview.runtime.problems, firstRun.plan, firstRun.pending);
  const offering = firstRun.plan !== null && (firstRun.plan.needs_runtime || firstRun.plan.needs_image);
  const create = () => setCreating(true);
  const hypervisor = hypervisorProblem(overview.runtime.problems);
  const first = (
    <>
      <HypervisorCard problem={hypervisor} />
      <FirstRunCard control={firstRun} />
      {warned.length > 0 && <NotReady problems={warned} onOpenSettings={onOpenSettings} />}
    </>
  );

  return (
    <section className="flex h-full flex-col">
      <PageHead
        title="Devices"
        tools={narrowing.offered && <Tools narrowing={narrowing} />}
        action={
          devices.length > 0 && (
            <Button onClick={create} disabled={images.length === 0}>
              <Plus /> New device
            </Button>
          )
        }
      >
        {!narrowing.offered && <Summary devices={devices} />}
      </PageHead>

      {devices.length > 0 ? (
        <DeviceCards
          overview={overview}
          narrowing={narrowing}
          idle={idle}
          leaving={leaving}
          drop={drop}
          onCreate={create}
          onRename={setRenaming}
          onSettings={(target) => setConfiguring(target.id)}
          onDelete={setDeleting}
          onRegister={setRegistering}
        >
          {first}
        </DeviceCards>
      ) : (
        <PageBody>
          {first}
          {!(offering && images.length === 0) && (
            <NoDevices quiet={hypervisor !== null || offering || warned.length > 0} hasImages={images.length > 0} onCreate={create} onOpenImages={onOpenImages} />
          )}
        </PageBody>
      )}

      <CreateDeviceDialog
        open={creating || start !== null}
        onOpenChange={(open) => (setCreating(open), !open && onStarted())}
        start={start}
        images={images}
        existing={devices}
        layers={overview.layers}
        canPrepare={overview.prepare}
        onCreated={(device) => (narrowing.showAll(), change((current) => current && { ...current, devices: [...current.devices.filter((item) => item.id !== device.id), device] }))}
      />
      <SettingsDialog
        device={devices.find((device) => device.id === configuring) ?? null}
        images={images}
        onClose={() => setConfiguring(null)}
        onSaved={() => void library.refresh()}
      />
      <RenameDialog
        device={renaming}
        onClose={() => setRenaming(null)}
        onRenamed={(device) => change((current) => current && { ...current, devices: current.devices.map((item) => (item.id === device.id ? device : item)) })}
      />
      <RegistrationDialog device={registering} onClose={() => setRegistering(null)} />
      <DeleteDialog device={deleting} onClose={() => setDeleting(null)} onDelete={(device) => void remove(device.id)} />
    </section>
  );
}

/** Deletes a device; its card leaves before the others move up. */
function useRemoval(change: React.Dispatch<React.SetStateAction<Overview | null>>) {
  const toast = useToast();
  const [leaving, setLeaving] = React.useState<string | null>(null);
  const drop = async (id: string) => {
    await api.deleteDevice(id);
    setLeaving(id);
    await new Promise((done) => window.setTimeout(done, LEAVE_MS));
    change((current) => current && { ...current, devices: current.devices.filter((item) => item.id !== id) });
    setLeaving(null);
  };
  const remove = (id: string) => drop(id).catch((cause) => toast(errorMessage(cause), "error"));
  return { leaving, drop, remove };
}

const HUES: Partial<Record<Group, Hue>> = { running: "success", starting: "brand", asleep: "violet", stopped: "quiet", failed: "danger" };

/** With many devices: how many are in each state, and pressed, only those; the search. */
function Tools({ narrowing }: { narrowing: Narrowing }) {
  const { devices, found, group, setGroup, search, setSearch } = narrowing;
  return (
    <>
      <FilterLine label="Show" value={group} options={groupsOf(devices, found, group).map((option) => ({ ...option, hue: HUES[option.value] }))} onChange={setGroup} />
      <SearchField label="Search by name, image, network or state" placeholder="Search devices" value={search} onChange={setSearch} className="ml-auto w-[300px] min-w-[140px] shrink" />
    </>
  );
}

function Summary({ devices }: { devices: Device[] }) {
  const { running, starting, asleep, all } = countDevices(devices);
  if (all === 0) return "No devices yet";
  return (
    <>
      <span>{all === 1 ? "1 device" : `${all} devices`}</span>
      {running > 0 && (
        <span className="inline-flex items-center gap-2 text-foreground">
          <Lamp hue="success" /> {running} running
        </span>
      )}
      {starting > 0 && (
        <span className="inline-flex items-center gap-2">
          <Lamp hue="brand" /> {starting} starting
        </span>
      )}
      {asleep > 0 && (
        <span className="inline-flex items-center gap-2">
          <Lamp hue="violet" /> {asleep} asleep
        </span>
      )}
    </>
  );
}

/** Shown only while devices cannot start: what is missing; the images folder is set in the settings. */
function NotReady({ problems, onOpenSettings }: { problems: Problem[]; onOpenSettings: () => void }) {
  return (
    <Alert
      tone="warning"
      title="Devices cannot start yet"
      className="mb-5 animate-rise"
      action={
        problems.some((problem) => problem.id === "images_folder") && (
          <Button size="sm" variant="secondary" onClick={onOpenSettings}>
            Settings
          </Button>
        )
      }
    >
      <ul>
        {problems.map((problem) => (
          <li key={problem.id}>{problemText(problem)}</li>
        ))}
      </ul>
    </Alert>
  );
}
