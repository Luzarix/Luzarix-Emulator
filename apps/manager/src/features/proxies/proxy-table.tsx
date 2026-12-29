// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { Device } from "@/shared/lib/ipc";
import { useRowWindow } from "@/shared/lib/use-row-window";
import type { Proxy } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { COLUMNS, ProxyRow, ROW_HEIGHT, WIDE_ONLY, type ProxyActions } from "./proxy-row";

/** How often "5 min ago" is said anew. */
const TICK_MS = 30_000;
export const NOBODY: readonly Device[] = [];

function useNow(): number {
  const [now, setNow] = React.useState(() => Date.now());
  React.useEffect(() => {
    const timer = window.setInterval(() => document.visibilityState === "visible" && setNow(Date.now()), TICK_MS);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}

/** The names of the columns; they stay in sight while the list scrolls. */
export function TableHead() {
  return (
    <div aria-hidden className={`${COLUMNS} h-6 text-[12px] text-text-3`}>
      <span>Proxy</span>
      <span>Exit address</span>
      <span className={WIDE_ONLY}>Seen as</span>
      <span>Latency</span>
      <span>Devices</span>
    </div>
  );
}

interface ProxyTableProps {
  ref: React.RefObject<HTMLUListElement | null>;
  rows: readonly Proxy[];
  users: ReadonlyMap<string, readonly Device[]>;
  actions: ProxyActions;
}

/** The proxies as rows; of a thousand only those in sight are made. */
export function ProxyTable({ ref, rows, users, actions }: ProxyTableProps) {
  const { checks, rotating } = useProxies();
  const now = useNow();
  const { from, to, style } = useRowWindow(ref, rows.length, ROW_HEIGHT);
  return (
    <ul ref={ref} aria-label="Proxies" style={style} className="lx-panel animate-rise overflow-hidden rounded-[22px]">
      {rows.slice(from, to).map((proxy, index) => (
        <ProxyRow
          key={proxy.id}
          proxy={proxy}
          place={from + index + 1}
          of={rows.length}
          users={users.get(proxy.id) ?? NOBODY}
          checking={checks.checking.has(proxy.id)}
          rotating={rotating.has(proxy.id)}
          now={now}
          actions={actions}
        />
      ))}
    </ul>
  );
}
