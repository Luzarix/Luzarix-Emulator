// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Globe, Plus, Server } from "lucide-react";
import { plain } from "@/shared/lib/words";
import { cn } from "@/shared/lib/cn";
import { HueIcon } from "@/shared/ui/hue";
import { Picker } from "@/shared/ui/picker";
import type { Proxy } from "./proxies-ipc";
import { matches, searchText } from "./proxy-list";
import { ProxyPlate } from "./proxy-plate";
import { choiceLine, stateOf, titleOf } from "./proxy-view";

/** More proxies than this can be searched. */
const FEW = 15;

/** What a device connects through: nothing, its own address, or a proxy of the list. */
export type Way = { way: "direct" } | { way: "own"; address: string } | { way: "listed"; id: string };

interface Option {
  key: string;
  title: string;
  line: string;
  warn: boolean;
  plate: React.ReactNode;
}

interface ProxyPickerProps {
  label: string;
  value: Way;
  list: readonly Proxy[];
  onChange: (way: Way) => void;
  /** "Add a proxy…" at the end of the list. */
  onAdd: () => void;
}

const DIRECT: Option = {
  key: "direct", title: "Direct connection", line: "The internet sees the address of this computer", warn: false, plate: <HueIcon hue="quiet" size="sm"><Globe /></HueIcon>,
};

function ownOption(address: string): Option {
  return { key: "own", title: "Own address", line: address, warn: false, plate: <HueIcon hue="cyan" size="sm"><Server /></HueIcon> };
}

function listedOption(proxy: Proxy): Option {
  const state = stateOf(proxy);
  return {
    key: proxy.id, title: titleOf(proxy), line: plain(choiceLine(proxy)), warn: state === "failed" || state === "problem", plate: <ProxyPlate proxy={proxy} size="sm" />,
  };
}

const keyOf = (way: Way) => (way.way === "listed" ? way.id : way.way);

/** A closed field that says what is chosen; open, the list to choose from. */
export function ProxyPicker({ label, value, list, onChange, onAdd }: ProxyPickerProps) {
  const chosen = keyOf(value);
  const own = value.way === "own" ? value.address : undefined;
  const options = React.useCallback(
    (search: string) => {
      const found = search ? list.filter((proxy) => matches(searchText(proxy), search)) : list;
      const first = search ? [] : own === undefined ? [DIRECT] : [DIRECT, ownOption(own)];
      return [...first, ...found.map(listedOption)].map((option) => ({ key: option.key, body: (lit: boolean) => <OptionBody option={option} lit={lit} /> }));
    },
    [list, own],
  );
  const choose = (key: string) => onChange(key === "direct" ? { way: "direct" } : key === "own" ? value : { way: "listed", id: key });
  return (
    <Picker
      label={label}
      chosen={chosen}
      options={options}
      search={list.length > FEW ? `Search ${list.length} proxies` : undefined}
      onChoose={choose}
      className="min-h-[54px] py-2"
      footer={
        <button
          type="button"
          onClick={onAdd}
          className="flex min-h-11 w-full shrink-0 cursor-pointer items-center gap-2.5 border-t border-white/[0.09] px-4 text-left text-[13px] font-medium text-brand-300 transition-colors hover:bg-white/[0.06] focus-visible:bg-white/[0.09] focus-visible:outline-none"
        >
          <Plus aria-hidden className="size-4" /> Add a proxy…
        </button>
      }
    >
      <OptionBody option={shownOption(value, list)} />
    </Picker>
  );
}

/** What the closed field says. */
function shownOption(value: Way, list: readonly Proxy[]): Option {
  if (value.way === "direct") return DIRECT;
  if (value.way === "own") return ownOption(value.address);
  const listed = list.find((proxy) => proxy.id === value.id);
  return listed ? listedOption(listed) : { ...DIRECT, title: "Not in the list any more", line: "Choose another one", warn: true };
}

function OptionBody({ option, lit }: { option: Option; lit?: boolean }) {
  return (
    <>
      {option.plate}
      <span className="min-w-0 flex-1">
        <span className="block truncate font-medium">{option.title}</span>
        <span title={option.warn ? option.line : undefined} className={cn("block truncate text-[12px]", option.warn ? "text-warning" : lit ? "text-text-2" : "text-text-3")}>
          {option.line}
        </span>
      </span>
    </>
  );
}
