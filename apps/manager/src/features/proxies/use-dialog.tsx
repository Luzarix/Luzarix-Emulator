// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, type Device } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { SearchField } from "@/shared/ui/search-field";
import { lookOf, Lamp } from "@/shared/ui/status";
import { Switch } from "@/shared/ui/switch";
import { withProxyId, withVersion } from "../device-settings/draft";
import type { Proxy } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { titleOf } from "./proxy-view";

/** More devices than this can be searched. */
const FEW = 10;

interface UseDialogProps {
  proxy: Proxy | null;
  devices: readonly Device[];
  onClose: () => void;
  onChanged: () => void;
}

/** The devices with a switch each: on, it connects through this proxy. */
export function UseDialog({ proxy, devices, onClose, onChanged }: UseDialogProps) {
  const [search, setSearch] = React.useState("");
  const { busy, errors, assign } = useAssign(proxy, onChanged);
  React.useEffect(() => setSearch(""), [proxy?.id]);
  const found = devices.filter((device) => device.name.toLowerCase().includes(search.trim().toLowerCase()));
  return (
    <Dialog
      open={proxy !== null}
      onOpenChange={(open) => !open && onClose()}
      title={proxy ? `Use ${titleOf(proxy)} on devices` : ""}
      description="A device that is on changes at once, and its open connections are closed. Switched off, a device connects directly."
      className="w-[min(560px,94vw)]"
      head={devices.length > FEW && <SearchField label="Search a device" value={search} onChange={setSearch} />}
      footer={<Button onClick={onClose}>Done</Button>}
    >
      {devices.length === 0 ? (
        <p className="py-4 text-[13px] text-text-2">There are no devices yet. A new device can be given a proxy when it is made.</p>
      ) : (
        <ul className="divide-y divide-white/[0.07] rounded-[16px] border border-white/[0.1] bg-ink/35">
          {found.map((device) => (
            <DeviceRow key={device.id} device={device} proxy={proxy} busy={busy.has(device.id)} error={errors.get(device.id)} onChange={(on) => void assign(device, on)} />
          ))}
        </ul>
      )}
    </Dialog>
  );
}

/** Changes the proxy alone in a device's configuration: that is taken while it runs, too. */
function useAssign(proxy: Proxy | null, onChanged: () => void) {
  const [busy, setBusy] = React.useState<ReadonlySet<string>>(new Set());
  const [errors, setErrors] = React.useState<ReadonlyMap<string, string>>(new Map());
  const id = proxy?.id;
  React.useEffect(() => setErrors(new Map()), [id]);
  const assign = async (device: Device, on: boolean) => {
    setBusy((all) => new Set(all).add(device.id));
    setErrors((all) => new Map([...all].filter(([key]) => key !== device.id)));
    try {
      const { config } = await api.getDeviceConfig(device.id);
      await api.updateDeviceConfig(device.id, withVersion(withProxyId(config, on ? id : undefined)));
    } catch (cause) {
      setErrors((all) => new Map(all).set(device.id, errorMessage(cause)));
    }
    onChanged();
    setBusy((all) => new Set([...all].filter((key) => key !== device.id)));
  };
  return { busy, errors, assign };
}

interface DeviceRowProps {
  device: Device;
  proxy: Proxy | null;
  busy: boolean;
  error?: string;
  onChange: (on: boolean) => void;
}

function DeviceRow({ device, proxy, busy, error, onChange }: DeviceRowProps) {
  const { find } = useProxies();
  const { network, status } = device;
  const { hue, label } = lookOf(status.state, device.suspended);
  const own = network.mode !== "none" ? network.proxy : undefined;
  const used = network.mode !== "none" ? network.proxy_id : undefined;
  const here = proxy !== null && used === proxy.id;
  const other = used && find(used);
  const now = network.mode === "none" ? "Offline: it has no network" : here ? "Through this proxy" : other ? `Through ${titleOf(other)}` : own ? `Through its own address ${own}` : used ? "Through a proxy that is not in the list" : "Direct connection";
  return (
    <li>
      <label className={`flex min-h-14 items-center gap-3.5 px-4 py-2.5 text-[13px] ${network.mode === "none" ? "" : "cursor-pointer"}`}>
        <span title={label} className="grid size-4 place-items-center">
          <Lamp hue={hue} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{device.name}</span>
          {error ? <span className="block text-[12px] leading-snug text-danger-text">{error}</span> : <span className="block truncate text-[12px] text-text-3">{busy ? "Changing…" : now}</span>}
        </span>
        <Switch checked={here} disabled={busy || network.mode === "none"} onCheckedChange={onChange} />
      </label>
    </li>
  );
}
