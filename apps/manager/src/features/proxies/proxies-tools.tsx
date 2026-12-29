// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { House } from "lucide-react";
import { Select } from "@/shared/ui/field";
import { FilterLine, type FilterOption } from "@/shared/ui/filter-line";
import { Progress } from "@/shared/ui/progress";
import { SearchField } from "@/shared/ui/search-field";
import { CheckControl } from "./check-control";
import { HOME_LIKE } from "./home-like";
import type { Proxy } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { countGroups, GROUPS, ORDERS, type Group, type Order } from "./proxy-list";

/** Checks everything that is shown, and by which service; while it goes on, how far it is and a way to stop it. */
export function CheckAll({ ids, narrowed }: { ids: string[]; narrowed: boolean }) {
  const { checks, check, stopChecks } = useProxies();
  const checking = checks.total > 1;
  return (
    <div className="relative flex items-center gap-3 text-[13px] text-text-2 tabular-nums">
      <span role="status" className="sr-only">
        {checking && `Checking ${checks.total} proxies`}
      </span>
      {checking && (
        <>
          <Progress label="Proxies checked" percent={(checks.done / checks.total) * 100} className="w-20" />
          <span>
            {checks.done} of {checks.total}
          </span>
        </>
      )}
      <CheckControl
        label={narrowed && ids.length > 0 ? `Check these ${ids.length}` : ids.length === 1 ? "Check it" : "Check all"}
        disabled={!checking && ids.length === 0}
        onStop={checking ? stopChecks : undefined}
        onCheck={() => check(ids)}
      />
    </div>
  );
}

const LOOKS: Partial<Record<Group, Pick<FilterOption<Group>, "hue" | "icon" | "title">>> = {
  working: { hue: "success" },
  home: { icon: <House aria-hidden className="size-3.5 text-success" />, title: HOME_LIKE },
  failed: { hue: "danger" },
};

interface ToolsProps {
  /** Those the search found. */
  proxies: readonly Proxy[];
  group: Group;
  onGroup: (group: Group) => void;
  search: string;
  onSearch: (search: string) => void;
  order: Order;
  onOrder: (order: Order) => void;
}

/** How many proxies are in each state, and pressed, only those; the search; the order. */
export function Tools({ proxies, group, onGroup, search, onSearch, order, onOrder }: ToolsProps) {
  const counts = countGroups(proxies);
  return (
    <>
      <FilterLine label="Show" value={group} options={GROUPS.map((option) => ({ ...option, ...LOOKS[option.value], count: counts[option.value] }))} onChange={onGroup} />
      <SearchField label="Search by name, address, place or device" placeholder="Search proxies" value={search} onChange={onSearch} className="ml-auto w-[300px] min-w-[140px] shrink" />
      <Select aria-label="Order" value={order} onChange={(event) => onOrder(event.target.value as Order)} className="h-9 w-[138px] text-[13px]">
        {ORDERS.map(({ value, label }) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </Select>
    </>
  );
}
