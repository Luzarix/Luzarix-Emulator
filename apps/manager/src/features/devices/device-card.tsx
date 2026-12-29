// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { LoaderCircle, Moon, MonitorSmartphone, Play, Power, TriangleAlert } from "lucide-react";
import { api, errorMessage, type Device } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { cn } from "@/shared/lib/cn";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { CheckBox } from "@/shared/ui/choice-cards";
import { CardLight } from "@/shared/ui/hue";
import { lookOf, Status } from "@/shared/ui/status";
import { Tooltip } from "@/shared/ui/tooltip";
import { useToast } from "@/shared/ui/toaster";
import { useDiagnosis } from "../diagnosis/diagnosis-provider";
import { useProxyRefusal } from "../proxies/use-proxy-refusal";
import { useSaved } from "../saved/saved-provider";
import { stepText } from "../saved/saving";
import { CardMenu } from "./card-menu";
import { DeviceFacts } from "./device-facts";
import { DevicePhone } from "./device-phone";
import { HealthLine } from "./health-line";
import { failureText } from "./recovery";
import { hasFailed } from "./summary";

export interface DeviceCardProps {
  device: Device;
  /** Its image as people know it: `Android 17`. */
  system: string;
  devicesDir: string;
  onRename: (device: Device) => void;
  onSettings: (device: Device) => void;
  onDelete: (device: Device) => void;
  /** The device has the user's Google services package: its registration helper is offered. */
  google?: boolean;
  onRegister?: (device: Device) => void;
  /** Nobody uses the running device: it has less of the processor (ADR 0030). */
  idle?: boolean;
  /** Deleted: it goes out of sight. */
  leaving?: boolean;
  /** One of the devices chosen for a common action; `selecting`: some are, and pressing a card chooses it too. */
  selected?: boolean;
  selecting?: boolean;
  /** `range`: everything from the one chosen last. Absent: nothing can be chosen now. */
  onChoose?: (id: string, range: boolean) => void;
}

/** One device: its screen, state, what it is and what can be done with it. */
export function DeviceCard(props: DeviceCardProps) {
  const { device, system, idle, leaving, selected, selecting, onChoose } = props;
  const { run, launching } = useRun(device);
  const { jobs } = useSaved();
  const busy = launching || jobs.has(device.id);
  const { state } = device.status;
  const failed = hasFailed(device.status) && !device.suspended;
  const open = () => run(() => api.openDeviceWindow(device.id));
  const start = () =>
    run(async () => {
      await api.startDevice(device.id);
      await api.openDeviceWindow(device.id);
    }, true);
  const main = state === "stopped" ? start : open;
  const blocked = state === "stopped" ? busy || !device.image_found : state === "stopping";
  const choose = (event: { shiftKey: boolean }) => onChoose?.(device.id, event.shiftKey);
  /** With Ctrl or Shift, or once something is chosen, a press on the card chooses it. */
  const chooses = (event: React.MouseEvent) => onChoose !== undefined && (selecting === true || event.ctrlKey || event.shiftKey);
  const pressed = (event: React.MouseEvent) => {
    const target = event.target as Element;
    if (chooses(event) && event.currentTarget.contains(target) && !target.closest("button, label")) choose(event);
  };
  const by = device.creator === "luzarix-manager" ? "" : ` · by ${creatorName(device.creator)}`;

  return (
    <article
      aria-label={device.name}
      data-hue={lookOf(state, device.suspended, failed).hue}
      onClick={pressed}
      onDoubleClick={() => !blocked && !selecting && main()}
      className={cn(
        "group/lit lx-panel lx-hued relative flex min-h-[236px] items-center gap-4 overflow-hidden rounded-[22px] p-4 pl-5",
        "transition-[border-color,translate] duration-180 ease-lx-soft hover:border-white/25",
        leaving ? "animate-leave" : "animate-rise",
      )}
    >
      <CardLight className="-top-24 -left-24 size-72" />
      <span aria-hidden className={cn("pointer-events-none absolute inset-0 rounded-[21px] border-2 border-brand-400 bg-brand-500/12 transition-opacity duration-150", !selected && "opacity-0")} />
      <DevicePhone device={device} disabled={blocked && !selecting} choosing={selecting} onPress={(event) => (chooses(event) ? choose(event) : main())} />
      <div className="relative flex min-w-0 flex-1 flex-col self-stretch">
        <div className="flex h-8 items-center gap-2">
          <Status state={state} asleep={device.suspended} failed={failed} />
          {idle && state === "running" && (
            <Badge title="Nobody is using it, so it takes less of the computer" className="h-5 px-2 text-[11px]">
              Idle
            </Badge>
          )}
          <div className="ml-auto flex items-center">
            {onChoose && (
              <label
                title="Select"
                className={cn(
                  "grid size-8 cursor-pointer place-items-center rounded-full transition-[opacity,background-color] duration-150 hover:bg-white/[0.07]",
                  !selecting && "opacity-0 group-hover/lit:opacity-100 has-focus-visible:opacity-100",
                )}
              >
                <CheckBox aria-label={`Select ${device.name}`} checked={selected ?? false} onChange={(event) => choose(event.nativeEvent as MouseEvent)} className="size-[18px]" />
              </label>
            )}
            <CardMenu {...props} />
          </div>
        </div>
        <h2 title={device.name} className="mt-1 truncate text-[16px] leading-6 font-semibold tracking-[-0.01em]">
          {device.name}
        </h2>
        <p title={`${device.image}${by}`} className="mb-2.5 truncate text-[12px] text-text-3">
          {system}
          {by}
        </p>
        <DeviceFacts device={device} />
        <Messages device={device} failed={failed} />
        <Actions device={device} busy={busy} blocked={blocked} main={main} stop={() => run(() => api.stopDevice(device.id))} />
      </div>
    </article>
  );
}

/** Runs a call of the card; a refusal is told, and a start that failed offers the file for a report. */
function useRun(device: Device) {
  const toast = useToast();
  const diagnose = useDiagnosis();
  const refusedByProxy = useProxyRefusal();
  const [launching, setLaunching] = React.useState(false);
  const run = async (action: () => Promise<unknown>, report?: boolean) => {
    setLaunching(true);
    try {
      await action();
    } catch (cause) {
      if (refusedByProxy(cause, device.name)) return;
      const offer = { label: "Diagnostic file…", run: () => diagnose({ id: device.id, name: device.name, running: false }) };
      toast(errorMessage(cause), "error", report ? offer : undefined);
    } finally {
      setLaunching(false);
    }
  };
  return { run, launching };
}

/** What the person should know about this device now; nothing in most cases. */
function Messages({ device, failed }: { device: Device; failed: boolean }) {
  const { jobs } = useSaved();
  const job = jobs.get(device.id);
  const on = device.status.state !== "stopped";
  const warning = failed ? plain(failureText(device.status)) : device.image_found ? null : "This Android image is not installed";
  return (
    <div className="mt-1.5 mb-2 flex min-h-[18px] flex-col gap-1 text-[12px] leading-[18px]">
      {job && (
        <p role="status" className="flex items-center gap-1.5 text-brand-300">
          <LoaderCircle className="size-3.5 animate-spin" /> {stepText(job.step)}
        </p>
      )}
      {!job && warning && (
        <p title={warning} className={cn("flex items-start gap-1.5", failed ? "text-danger-text" : "text-warning")}>
          <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
          <span className="line-clamp-2">{warning}</span>
        </p>
      )}
      <HealthLine issues={device.health} />
      {on && device.notices?.map((notice) => <p key={notice.kind} className="text-text-2">{plain(notice.message)}</p>)}
    </div>
  );
}

function Actions({ device, busy, blocked, main, stop }: { device: Device; busy: boolean; blocked: boolean; main: () => void; stop: () => void }) {
  const { refusals, sleep } = useSaved();
  const { state } = device.status;
  const row = useFocusInRow(!busy && !blocked);
  if (state === "stopped") {
    return (
      <div {...row} className="mt-auto flex">
        <Button size="sm" variant="card" className="min-w-24" disabled={blocked} onClick={main}>
          <Play className="fill-current" /> {device.suspended ? "Wake up" : "Start"}
        </Button>
      </div>
    );
  }
  const refused = refusals.get(device.id);
  return (
    <div {...row} className="mt-auto flex gap-1.5">
      <Button size="sm" variant="card" className="min-w-20" disabled={blocked} onClick={main}>
        <MonitorSmartphone /> Open
      </Button>
      {state === "running" && (
        <Tooltip label={refused ?? "Sleep: the apps stay open"}>
          <span>
            <Button size="icon-sm" variant="secondary" aria-label="Sleep" disabled={busy || refused !== undefined} onClick={() => sleep(device)}>
              <Moon />
            </Button>
          </span>
        </Tooltip>
      )}
      <Tooltip label="Turn off">
        <Button size="icon-sm" variant="secondary" aria-label="Stop" disabled={busy || state === "stopping"} onClick={stop}>
          <Power />
        </Button>
      </Tooltip>
    </div>
  );
}

/** "Stop" goes with the device it ends, "Sleep" can be refused and stays off: the focus they had goes to the card's main
 *  button as soon as that can be pressed. */
function useFocusInRow(ready: boolean) {
  const row = React.useRef<HTMLDivElement>(null);
  const had = React.useRef(false);
  React.useEffect(() => {
    if (ready && had.current && document.activeElement === document.body) row.current?.querySelector("button")?.focus();
  }, [ready]);
  return {
    ref: row,
    onFocus: () => void (had.current = true),
    onBlur: (event: React.FocusEvent) => void (had.current = (event.target as HTMLButtonElement).disabled),
  };
}

/** A program that uses the emulator service, as people know it. */
function creatorName(creator: string): string {
  return creator === "luzarix-engine" ? "Luzarix Workflow Builder" : creator;
}
