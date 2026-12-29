// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { MoreHorizontal, Pencil, RefreshCw, Shuffle, Smartphone, Trash2 } from "lucide-react";
import type { Device } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import { Button } from "@/shared/ui/button";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/shared/ui/menu";
import { Lamp } from "@/shared/ui/status";
import type { Proxy } from "./proxies-ipc";
import { Exit, OPENS, SeenAs } from "./proxy-exit";
import { ProxyPlate } from "./proxy-plate";
import { addressOf, carriesUdp, KINDS, titleOf } from "./proxy-view";

/** The columns of the list, the same for its head and its rows. */
export const COLUMNS =
  "grid grid-cols-[minmax(0,1.45fr)_minmax(0,1.45fr)_72px_minmax(0,1fr)_104px] items-center gap-4 px-4 min-[1080px]:grid-cols-[minmax(0,1.3fr)_minmax(0,1.3fr)_minmax(0,1fr)_72px_minmax(0,1fr)_104px]";

/** A column that only a wide window has room for. */
export const WIDE_ONLY = "max-[1079px]:hidden";

/** Of every row, in pixels: the list counts with it. */
export const ROW_HEIGHT = 64;

export interface ProxyActions {
  check: (proxy: Proxy) => void;
  rotate: (proxy: Proxy) => void;
  use: (proxy: Proxy) => void;
  edit: (proxy: Proxy) => void;
  remove: (proxy: Proxy) => void;
}

interface ProxyRowProps {
  proxy: Proxy;
  /** Its number in the list, and how many there are: not all of them are drawn. */
  place: number;
  of: number;
  /** The devices that use it. */
  users: readonly Device[];
  checking: boolean;
  rotating: boolean;
  /** The clock of the page: how long ago the check was. */
  now: number;
  actions: ProxyActions;
}

/** One proxy: what it is, where the internet sees it, how quick it is, who uses it. Made again only when it says something
 *  else. */
export const ProxyRow = React.memo(function ProxyRow({ proxy, place, of, users, checking, rotating, now, actions }: ProxyRowProps) {
  const busy = checking || rotating;
  const check = proxy.last_check?.ok && !proxy.problem ? proxy.last_check : undefined;
  return (
    <li
      aria-label={titleOf(proxy)}
      aria-posinset={place}
      aria-setsize={of}
      style={{ height: ROW_HEIGHT }}
      className={cn(COLUMNS, "text-[13px] transition-colors duration-180 hover:bg-white/[0.04]", place > 1 && "border-t border-white/[0.07]")}
    >
      <div className="flex min-w-0 items-center gap-3">
        <ProxyPlate proxy={proxy} busy={busy} />
        <div className="min-w-0">
          <p title={titleOf(proxy)} className="truncate font-medium">
            {titleOf(proxy)}
          </p>
          <p className="truncate text-[12px] text-text-3">{[KINDS[proxy.kind], proxy.name ? addressOf(proxy) : proxy.username].filter(Boolean).join(" · ")}</p>
        </div>
      </div>
      <Exit proxy={proxy} checking={checking} rotating={rotating} now={now} />
      <div className={WIDE_ONLY}>
        <SeenAs check={check} />
      </div>
      <div className="tabular-nums">
        {check?.latency_ms === undefined ? <p className="text-text-3">—</p> : <p>{check.latency_ms} ms</p>}
        {check && <p className="text-[12px] text-text-3">{carriesUdp(proxy) ? "UDP" : "TCP only"}</p>}
      </div>
      <Users users={users} onOpen={() => actions.use(proxy)} />
      <div className="flex justify-end gap-1">
        {proxy.can_rotate && (
          <Button size="icon-sm" variant="ghost" aria-label="Change the exit address" title="Change the exit address" disabled={busy} onClick={() => actions.rotate(proxy)}>
            <Shuffle />
          </Button>
        )}
        <Button size="icon-sm" variant="ghost" aria-label="Check" title="Check" disabled={busy} onClick={() => actions.check(proxy)}>
          <RefreshCw />
        </Button>
        <RowMenu proxy={proxy} busy={busy} actions={actions} />
      </div>
    </li>
  );
});

/** How many devices are named. */
const NAMED = 2;

function Users({ users, onOpen }: { users: readonly Device[]; onOpen: () => void }) {
  const on = users.some((device) => device.status.state !== "stopped");
  const more = users.length - NAMED;
  return (
    <button
      type="button"
      title={users.length > 0 ? users.map((device) => device.name).join("\n") : undefined}
      onClick={onOpen}
      className={cn(OPENS, "flex items-center gap-2")}
    >
      {users.length === 0 ? (
        <span className="truncate text-text-3">Use on devices…</span>
      ) : (
        <>
          {on ? <Lamp hue="success" /> : <Smartphone aria-hidden className="size-3.5 shrink-0 text-text-3" />}
          <span className="truncate">
            {users
              .slice(0, NAMED)
              .map((device) => device.name)
              .join(", ")}
          </span>
          {more > 0 && <span className="shrink-0 text-text-2">+{more}</span>}
        </>
      )}
    </button>
  );
}

function RowMenu({ proxy, busy, actions }: { proxy: Proxy; busy: boolean; actions: ProxyActions }) {
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="icon-sm" variant="ghost" aria-label="More">
          <MoreHorizontal />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        <MenuItem onSelect={() => actions.use(proxy)}>
          <Smartphone /> Use on devices…
        </MenuItem>
        <MenuItem disabled={busy} onSelect={() => actions.check(proxy)}>
          <RefreshCw /> Check
        </MenuItem>
        {proxy.can_rotate && (
          <MenuItem disabled={busy} onSelect={() => actions.rotate(proxy)}>
            <Shuffle /> Change the exit address
          </MenuItem>
        )}
        <MenuItem onSelect={() => actions.edit(proxy)}>
          <Pencil /> Edit…
        </MenuItem>
        <MenuSeparator />
        <MenuItem danger onSelect={() => actions.remove(proxy)}>
          <Trash2 /> Delete…
        </MenuItem>
      </MenuContent>
    </Menu>
  );
}
