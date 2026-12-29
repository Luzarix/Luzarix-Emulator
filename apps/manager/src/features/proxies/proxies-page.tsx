// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Plus } from "lucide-react";
import type { Device } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { NothingFound } from "@/shared/ui/nothing-found";
import { PageBody } from "@/shared/ui/page-body";
import { PageHead } from "@/shared/ui/page-head";
import { Lamp } from "@/shared/ui/status";
import { AddDialog } from "./add-dialog";
import { DeleteProxyDialog } from "./delete-dialog";
import { EditDialog } from "./edit-dialog";
import { NoProxies } from "./no-proxies";
import type { Proxy } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { CheckAll, Tools } from "./proxies-tools";
import { countProxies, inGroup, matches, ordered, searchText, usersOf, type Group, type Order } from "./proxy-list";
import type { ProxyActions } from "./proxy-row";
import { NOBODY, ProxyTable, TableHead } from "./proxy-table";
import { UseDialog } from "./use-dialog";

/** Fewer proxies are seen at a glance: no search, no states and no order for them, unless the list is narrowed already. */
const FEW = 5;

type Shown = { dialog: "add" } | { dialog: "use" | "edit" | "delete"; id: string };

/** The proxies devices can connect through: what they are, whether they work and who uses them. */
export function ProxiesPage({ devices, onDevicesChanged }: { devices: readonly Device[]; onDevicesChanged: () => void }) {
  const { list, error, check, rotate, asked } = useProxies();
  const [search, setSearch] = React.useState(asked?.search ?? "");
  const [group, setGroup] = React.useState<Group>("all");
  const [order, setOrder] = React.useState<Order>("added");
  const [shown, setShown] = React.useState<Shown | null>(null);
  const users = useUsers(devices);
  const found = React.useMemo(() => (search.trim() ? list.filter((proxy) => matches(searchText(proxy, users.get(proxy.id)), search)) : list), [list, users, search]);
  const rows = React.useMemo(() => ordered(found.filter((proxy) => inGroup(proxy, group)), order), [found, group, order]);
  // The same functions for every render: a row is made again only when its proxy says something else.
  const actions = React.useMemo<ProxyActions>(
    () => ({
      check: (proxy) => check([proxy.id]),
      rotate,
      use: ({ id }) => setShown({ dialog: "use", id }),
      edit: ({ id }) => setShown({ dialog: "edit", id }),
      remove: ({ id }) => setShown({ dialog: "delete", id }),
    }),
    [check, rotate],
  );
  const table = React.useRef<HTMLUListElement>(null);
  const showAll = () => {
    setSearch("");
    setGroup("all");
  };
  // New ones stand at the end of the list as it was added: they are brought into sight.
  const showAdded = () => {
    showAll();
    setOrder("added");
    window.requestAnimationFrame(() => table.current?.scrollIntoView({ block: "end" }));
  };

  const narrowable = list.length > FEW || search !== "" || group !== "all";

  return (
    <section className="flex h-full flex-col">
      <PageHead
        title="Proxies"
        tools={narrowable && <Tools proxies={found} group={group} onGroup={setGroup} search={search} onSearch={setSearch} order={order} onOrder={setOrder} />}
        action={
          list.length > 0 && (
            <>
              <CheckAll ids={rows.map((proxy) => proxy.id)} narrowed={rows.length < list.length} />
              <Button onClick={() => setShown({ dialog: "add" })}>
                <Plus /> Add proxies
              </Button>
            </>
          )
        }
      >
        <Summary proxies={list} brief={narrowable} />
      </PageHead>
      {error && (
        <Alert tone="danger" className="mx-8 my-2">
          {error}
        </Alert>
      )}
      {rows.length > 0 && (
        <div className={cn("px-8", narrowable && "pt-2")}>
          <TableHead />
        </div>
      )}
      <PageBody>
        {list.length === 0 ? (
          <NoProxies onAdd={() => setShown({ dialog: "add" })} />
        ) : rows.length === 0 ? (
          <NothingShown search={search} found={found.length} group={group} onClear={showAll} />
        ) : (
          <ProxyTable ref={table} rows={rows} users={users} actions={actions} />
        )}
      </PageBody>

      <Dialogs shown={shown} show={setShown} devices={devices} users={users} onAdded={showAdded} onDevicesChanged={onDevicesChanged} />
    </section>
  );
}

interface DialogsProps {
  shown: Shown | null;
  show: (shown: Shown | null) => void;
  devices: readonly Device[];
  users: Map<string, Device[]>;
  onAdded: () => void;
  onDevicesChanged: () => void;
}

/** What the page opens: adding, or one thing done with the proxy that was chosen. */
function Dialogs({ shown, show, devices, users, onAdded, onDevicesChanged }: DialogsProps) {
  const { find } = useProxies();
  const chosen = shown && shown.dialog !== "add" ? (find(shown.id) ?? null) : null;
  const own = chosen ? (users.get(chosen.id) ?? NOBODY) : NOBODY;
  const dialog = (name: Shown["dialog"]) => (shown?.dialog === name ? chosen : null);
  const close = () => show(null);
  return (
    <>
      {shown?.dialog === "add" && <AddDialog onClose={close} onAdded={onAdded} />}
      <UseDialog proxy={dialog("use")} devices={devices} onClose={close} onChanged={onDevicesChanged} />
      <EditDialog proxy={dialog("edit")} users={own} onClose={close} />
      <DeleteProxyDialog proxy={dialog("delete")} users={own} onClose={close} onDeleted={onDevicesChanged} onUse={(id) => show({ dialog: "use", id })} />
    </>
  );
}

/** Who uses each proxy; the same list of devices while its members are the same, so that rows stay as they are. */
function useUsers(devices: readonly Device[]): Map<string, Device[]> {
  const before = React.useRef<Map<string, Device[]>>(new Map());
  return React.useMemo(() => {
    const users = usersOf(devices);
    for (const [id, own] of users) {
      const old = before.current.get(id);
      if (old && old.length === own.length && old.every((device, index) => device.name === own[index].name && device.status.state === own[index].status.state)) users.set(id, old);
    }
    before.current = users;
    return users;
  }, [devices]);
}

/** `brief`: how many work and do not is said by the states to choose from. */
function Summary({ proxies, brief }: { proxies: readonly Proxy[]; brief: boolean }) {
  const { all, working, failed, problem, unchecked } = countProxies(proxies);
  if (all === 0) return "None yet";
  if (brief) return unchecked > 0 && `${unchecked} not checked yet`;
  return (
    <>
      <span>{all === 1 ? "1 proxy" : `${all} proxies`}</span>
      {working > 0 && (
        <span className="inline-flex items-center gap-2 text-foreground">
          <Lamp hue="success" /> {working} working
        </span>
      )}
      {failed + problem > 0 && (
        <span className="inline-flex items-center gap-2">
          <Lamp hue="danger" /> {failed + problem} not working
        </span>
      )}
      {unchecked > 0 && <span>{unchecked} not checked</span>}
    </>
  );
}

const NONE_IN: Record<Exclude<Group, "all">, { title: string; text: string }> = {
  working: { title: "None is working", text: "A check tells which ones work." },
  home: { title: "None is home-like", text: "Such a proxy leaves by Linux or Android, carries UDP and keeps its address, as a phone at home does." },
  failed: { title: "None that does not work", text: "All proxies that were checked work." },
};

/** Why the list is empty although there are proxies. `found`: how many the search found, whatever their state. */
function NothingShown({ search, found, group, onClear }: { search: string; found: number; group: Group; onClear: () => void }) {
  const searched = search.trim();
  if (found === 0 || group === "all") {
    return (
      <NothingFound title={`Nothing found for “${searched}”`} all="Show all proxies" onClear={onClear}>
        The search looks at names, addresses, places, networks, states and devices.
      </NothingFound>
    );
  }
  const { title, text } = NONE_IN[group];
  return (
    <NothingFound title={title} all="Show all proxies" onClear={onClear}>
      {searched ? `Of ${found === 1 ? "the one" : `the ${found}`} found for “${searched}”.` : text}
    </NothingFound>
  );
}
