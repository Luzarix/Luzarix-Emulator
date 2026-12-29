// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { Device, Image } from "@/shared/lib/ipc";
import { inGroup, matches, searchText, type Group } from "./device-list";
import { imageName } from "./summary";

/** Fewer devices are seen at a glance: no search and no states for them. */
export const MANY = 6;

/** What the page shows of the devices: those in the chosen state that the search finds. */
export function useNarrowing(devices: readonly Device[], images: readonly Image[]) {
  const [search, setSearch] = React.useState("");
  const [group, setGroup] = React.useState<Group>("all");
  const narrowed = search.trim() !== "" || group !== "all";
  const found = search.trim() ? devices.filter((device) => matches(searchText(device, imageName(device.image, images)), search)) : devices;
  const showAll = () => {
    setSearch("");
    setGroup("all");
  };
  return { search, setSearch, group, setGroup, narrowed, offered: devices.length >= MANY || narrowed, devices, found, shown: found.filter((device) => inGroup(device, group)), showAll };
}

export type Narrowing = ReturnType<typeof useNarrowing>;
