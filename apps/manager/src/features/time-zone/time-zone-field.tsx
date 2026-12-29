// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { Picker } from "@/shared/ui/picker";
import { automaticLine, chosenLine, type Through } from "./automatic";
import { useZones } from "./use-zones";
import { zoneName, zoneOfComputer, type Zone } from "./zones";

const AUTOMATIC = "automatic";

interface TimeZoneProps {
  /** Empty: that of the place the device goes online from. */
  value: string;
  through: Through;
  onChange: (zone: string) => void;
}

/** "Time zone" of both dialogs (ADR 0053): what the device will have, and the choice of another one. */
export function TimeZoneField({ value, through, onChange }: TimeZoneProps) {
  const zones = useZones();
  const { line, warn } = value ? chosenLine(value, through, new Date()) : { line: automaticLine(through, zoneOfComputer()), warn: false };
  const options = React.useCallback(
    (search: string) => [
      ...(search ? [] : [{ key: AUTOMATIC, body: () => <AutomaticLine /> }]),
      ...(zones ?? []).filter((zone) => matches(zone.text, search)).map((zone) => ({ key: zone.id, body: () => <ZoneLine zone={zone} /> })),
    ],
    [zones],
  );
  const name = zoneName(value);
  return (
    <div role="group" aria-label="Time zone" className="flex items-center justify-between gap-5 text-[13px]">
      <div className="min-w-0">
        <p className="font-medium">Time zone</p>
        <p role="status" className={cn("mt-1 text-[12px] leading-snug", warn ? "text-warning" : "text-text-3")}>
          {line}
        </p>
      </div>
      <Picker
        label="Time zone"
        chosen={value ? (zones?.find((zone) => zone.id === value || zone.name === name)?.id ?? value) : AUTOMATIC}
        options={options}
        search="Search city, country or UTC+2"
        onChoose={(key) => onChange(key === AUTOMATIC ? "" : key)}
        className="h-10 w-[220px] shrink-0"
        contentClassName="h-[340px] w-[340px]"
        align="end"
      >
        <span className="min-w-0 flex-1 truncate">{value ? name : "Automatic"}</span>
      </Picker>
    </div>
  );
}

/** Every word has to be somewhere: `berlin`, `united denver`. */
const matches = (text: string, search: string) => search.toLowerCase().split(/\s+/).every((word) => text.includes(word));

function AutomaticLine() {
  return (
    <span className="min-w-0 flex-1 px-1">
      <span className="block font-medium">Automatic</span>
      <span className="block text-[12px] text-text-2">That of the place the device goes online from</span>
    </span>
  );
}

function ZoneLine({ zone }: { zone: Zone }) {
  return (
    <>
      <span className="min-w-0 flex-1 truncate px-1">
        {zone.name} {zone.country && <span className="text-[12px] text-text-3">{zone.country}</span>}
      </span>
      <span className="shrink-0 text-[12px] text-text-2 tabular-nums">{zone.offset}</span>
    </>
  );
}
