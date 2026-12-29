// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { CommandError } from "@/shared/lib/ipc";
import { errorMessage } from "@/shared/lib/ipc";
import { Button } from "@/shared/ui/button";
import { Field, Input } from "@/shared/ui/field";
import { proxiesIpc } from "../proxies/proxies-ipc";
import { useProxies } from "../proxies/proxies-provider";
import { ProxyField } from "../proxies/proxy-field";
import type { Way } from "../proxies/proxy-picker";
import { member, withProxy, withProxyId } from "./draft";
import { proxyWithoutUser } from "./portable";
import type { SectionProps } from "./sections";

/** The proxy of a device that exists: one of the list, or the address in its own configuration. */
export function DeviceProxyField({ config, change, on }: Pick<SectionProps, "config" | "change"> & { on: boolean }) {
  const { supported } = useProxies();
  const own = (member(config, "network.proxy") as string | undefined) ?? "";
  const listed = member(config, "network.proxy_id") as string | undefined;
  if (!supported) {
    return (
      <Field className="col-span-full" label="Proxy" hint="All of the device's traffic goes through it. Empty: a direct connection.">
        <Input
          className="font-mono text-[13px]"
          value={own}
          placeholder="socks5://user:password@host:1080"
          onChange={(event) => change((current) => withProxy(current, event.target.value))}
        />
      </Field>
    );
  }
  const value: Way = own ? { way: "own", address: proxyWithoutUser(own) } : listed ? { way: "listed", id: listed } : { way: "direct" };
  const choose = (way: Way) => way.way !== "own" && change((current) => withProxyId(current, way.way === "listed" ? way.id : undefined));
  return (
    <>
      <ProxyField value={value} onChange={choose} note={own ? <MoveToList url={own} onMoved={(id) => choose({ way: "listed", id })} /> : undefined} />
      {on && <p className="col-span-full -mt-1 text-[12px] leading-[18px] text-text-2">A saved change is used at once, and the device’s open connections are closed. Its time zone follows at the next start.</p>}
    </>
  );
}

/** The device's own address becomes a proxy of the list, which keeps its password sealed. */
function MoveToList({ url, onMoved }: { url: string; onMoved: (id: string) => void }) {
  const { reload, check, find } = useProxies();
  const [moving, setMoving] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const move = async () => {
    setMoving(true);
    setError(null);
    try {
      const { id } = await proxiesIpc.add(url);
      await reload();
      check([id]);
      onMoved(id);
    } catch (cause) {
      // The list has it already: the service names that one.
      const same = (cause as CommandError | null)?.detail;
      if (same && find(same)) onMoved(same);
      else setError(errorMessage(cause));
    } finally {
      setMoving(false);
    }
  };
  return (
    <div className="flex items-start justify-between gap-4 text-[12px] leading-[18px]">
      {error ? <p className="min-w-0 text-danger-text">{error}</p> : <p className="min-w-0 text-text-3">It stands in this device’s configuration alone, with its password readable. In the list it can be checked and used by other devices.</p>}
      <Button size="sm" variant="secondary" disabled={moving} onClick={() => void move()}>
        {moving ? "Moving…" : "Move to the list"}
      </Button>
    </div>
  );
}
