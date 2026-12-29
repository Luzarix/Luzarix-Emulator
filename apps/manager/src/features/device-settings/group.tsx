// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { ChoiceCards } from "@/shared/ui/choice-cards";
import { Segmented, type SegmentedOption } from "@/shared/ui/segmented";
import { SwitchRow } from "@/shared/ui/switch";

/** A named row of buttons. Not a `<label>`: a click on its title must not press the first one. */
export function Group({ label, aside, hint, children }: { label: string; aside?: string; hint?: string; children: React.ReactNode }) {
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-2">
      <span className="flex flex-wrap items-baseline justify-between gap-x-4 text-[13px] font-medium">
        {label}
        {aside && <span className="text-[12px] font-normal text-text-3">{aside}</span>}
      </span>
      {children}
      {hint && <span className="text-[12px] leading-snug text-text-3">{hint}</span>}
    </div>
  );
}

interface ChoiceProps {
  label: string;
  hint?: string;
  /** Empty: the member is left out. */
  value: string;
  options: SegmentedOption<string>[];
  /** What leaving it out gives (`4 cores`): adds the choice "Default" and says what it is. */
  standard?: string;
  /** The word for it. */
  standardWord?: string;
  /** As high as one whose choices have a second line: beside such a one. */
  tall?: boolean;
  onChange: (value: string) => void;
}

export function ChoiceField({ label, hint, value, options, standard, standardWord = "Default", tall, onChange }: ChoiceProps) {
  // Under the word where the other choices have a second line too, else beside the title: all plates stay alike.
  const lines = options.some((option) => option.hint);
  const all = standard === undefined ? options : [{ value: "", label: standardWord, hint: lines ? standard : undefined }, ...options];
  return (
    <Group label={label} hint={hint} aside={standard === undefined || lines ? undefined : `${standardWord}: ${standard}`}>
      <Segmented label={label} value={value} onChange={onChange} options={all} className={cn(tall && "[&>button]:min-h-11")} />
    </Group>
  );
}

interface NamedProps extends Omit<ChoiceProps, "standard" | "standardWord"> {
  /** The option that leaving the member out gives; not known: "Default" is a choice of its own. */
  standard: string | undefined;
}

/** For a member whose default is one of the options: it is offered once, under its own name. Choosing it leaves the
 *  member out; one that is written already stays written while nothing else is chosen. */
export function NamedField({ value, standard, options, onChange, ...rest }: NamedProps) {
  const usual = options.find((option) => option.value === standard);
  if (!usual) return <ChoiceField {...rest} value={value} standard="the profile’s" options={options} onChange={onChange} />;
  const shown = value || usual.value;
  return (
    <Group label={rest.label} hint={rest.hint} aside={shown === usual.value ? undefined : `Default: ${usual.label}`}>
      <Segmented label={rest.label} value={shown} options={options} onChange={(next) => next !== shown && onChange(next === usual.value ? "" : next)} />
    </Group>
  );
}

interface CardProps {
  label: string;
  /** Empty: the member is left out. */
  value: string;
  /** The option that leaving the member out gives; not known: that is a card of its own. */
  standard: string | undefined;
  options: { value: string; label: string; says: string }[];
  hint?: string;
  onChange: (value: string) => void;
}

/** As `NamedField`, with the sentence about each choice in sight: for a section with room. */
export function CardField({ label, value, standard, options, hint, onChange }: CardProps) {
  const usual = options.some((option) => option.value === standard) ? standard : undefined;
  const cards = options.map(({ value, label, says }) => ({ value, title: label, text: says, badge: value === usual ? "Default" : undefined }));
  const shown = value || usual || "";
  return (
    <div className="@container flex flex-col gap-2">
      <ChoiceCards
        label={label}
        value={shown}
        options={usual === undefined ? [{ value: "", title: "Default", text: "What the profile of the device says." }, ...cards] : cards}
        onChange={(next) => next !== shown && onChange(next === usual ? "" : next)}
        className="@[600px]:auto-cols-fr @[600px]:grid-flow-col"
      />
      {hint && <p className="text-[12px] leading-snug text-text-3">{hint}</p>}
    </div>
  );
}

/** Two fields beside each other where there is room, the first with more of it. */
export function Pair({ children }: { children: React.ReactNode }) {
  return (
    <div className="@container">
      <div className="grid items-start gap-x-4 gap-y-5 @[640px]:grid-cols-[3fr_2fr]">{children}</div>
    </div>
  );
}

/** Switches that belong together, in one frame; `pairs`: two in a row where there is room. */
export function Switches({ pairs, children }: { pairs?: boolean; children: React.ReactNode }) {
  return (
    <div className="@container rounded-[16px] border border-white/[0.1] bg-ink/35 px-4 py-4">
      <div className={cn("grid gap-x-10 gap-y-4", pairs && "@[480px]:grid-cols-2")}>{children}</div>
    </div>
  );
}

interface OnOffProps {
  label: string;
  hint?: string;
  value: boolean | undefined;
  /** What leaving it out gives; not known: a third choice says so. */
  standard: boolean | undefined;
  onChange: (value: boolean | undefined) => void;
}

const ON_OFF = [
  { value: "on", label: "On" },
  { value: "off", label: "Off" },
];

/** A member that is on or off. */
export function OnOffField({ label, hint, value, standard, onChange }: OnOffProps) {
  if (standard === undefined) {
    const chosen = value === undefined ? "" : value ? "on" : "off";
    return <ChoiceField label={label} hint={hint} value={chosen} standard="the profile’s" options={ON_OFF} onChange={(next) => onChange(next === "" ? undefined : next === "on")} />;
  }
  return <SwitchRow label={label} hint={hint} checked={value ?? standard} onChange={(on) => onChange(on === standard ? undefined : on)} />;
}

/** The offered numbers and, when the configuration has another one, that one too. */
export function withCurrent(offered: readonly number[], current: number | undefined): number[] {
  return current === undefined || offered.includes(current) ? [...offered] : [...offered, current].sort((a, b) => a - b);
}
