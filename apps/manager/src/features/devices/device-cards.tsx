// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { Device, Overview } from "@/shared/lib/ipc";
import { NothingFound } from "@/shared/ui/nothing-found";
import { PageBody } from "@/shared/ui/page-body";
import { hasGoogle } from "../google/google";
import type { BulkAction } from "./bulk";
import { BulkBar } from "./bulk-bar";
import { DeviceCard, type DeviceCardProps } from "./device-card";
import { DeleteSeveralDialog } from "./device-dialogs";
import { NextPlace } from "./device-places";
import { imageName } from "./summary";
import { useBulk } from "./use-bulk";
import type { Narrowing } from "./use-narrowing";
import { useRoomForNext } from "./use-room-for-next";
import { useSelection } from "./use-selection";

interface DeviceCardsProps extends Pick<DeviceCardProps, "onRename" | "onSettings" | "onDelete" | "onRegister"> {
  overview: Overview;
  narrowing: Narrowing;
  idle: ReadonlySet<string>;
  /** Deleted: it goes out of sight. */
  leaving: string | null;
  /** Deletes one device, or fails with the reason. */
  drop: (id: string) => Promise<void>;
  onCreate: () => void;
  /** Above the cards. */
  children?: React.ReactNode;
}

/** What is being done with the chosen ones is not to be changed. */
const NOT_NOW = () => {};

/** The devices the page shows as cards; several of them can be chosen, and something done with them together. */
export function DeviceCards({ overview, narrowing, idle, leaving, drop, onCreate, children, ...card }: DeviceCardsProps) {
  const { shown, narrowed, showAll } = narrowing;
  const { chosen, choose, only, clear } = useSelection(shown.map((device) => device.id));
  const { work, run, stop } = useBulk(drop);
  const [deleting, setDeleting] = React.useState<Device[] | null>(null);
  const { grid, room } = useRoomForNext(shown.length);
  const { devices, images } = overview;
  const act = async (action: BulkAction, takers: Device[]) => only(await run(action, takers));
  const selecting = chosen.size > 0 || work !== null;

  return (
    <>
      <PageBody barred={selecting}>
        {children}
        {shown.length === 0 && (
          <NothingFound title={narrowing.found.length === 0 ? `Nothing found for “${narrowing.search.trim()}”` : "No device is in this state now"} all="Show all devices" onClear={showAll}>
            {narrowing.found.length === 0 ? "The search looks at names, images, networks and states." : null}
          </NothingFound>
        )}
        <div ref={grid} className="grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-4">
          {shown.map((device) => (
            <DeviceCard
              key={device.id}
              device={device}
              system={imageName(device.image, images)}
              idle={idle.has(device.id)}
              leaving={leaving === device.id}
              devicesDir={`${overview.data_dir}\\devices`}
              google={hasGoogle(device, overview.layers)}
              selected={chosen.has(device.id)}
              selecting={selecting}
              onChoose={devices.length < 2 ? undefined : work ? NOT_NOW : choose}
              {...card}
            />
          ))}
          {images.length > 0 && !narrowed && room && <NextPlace onCreate={onCreate} />}
        </div>
      </PageBody>
      {selecting && (
        <BulkBar
          devices={shown.filter((device) => chosen.has(device.id))}
          shown={shown.length}
          work={work}
          onAction={(action, takers) => (action === "delete" ? setDeleting(takers) : void act(action, takers))}
          onStop={stop}
          onAll={() => only(shown.map((device) => device.id))}
          onClear={clear}
        />
      )}
      <DeleteSeveralDialog devices={deleting} onClose={() => setDeleting(null)} onDelete={(takers) => void act("delete", takers)} />
    </>
  );
}
