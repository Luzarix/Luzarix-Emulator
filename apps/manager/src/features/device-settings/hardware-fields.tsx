// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { memory } from "@/shared/lib/format";
import { ChoiceField, withCurrent } from "./group";
import { CPUS, MEMORY_MIB, SCREENS } from "./presets";
import { cpuChoices } from "./usage";

interface NumberProps {
  value: number | undefined;
  /** The profile's default, `profile` when its number is unknown; absent where a value must be chosen (a new device). */
  standard?: number | "profile";
  onChange: (value: number | undefined) => void;
  standardWord?: string;
}

const numberOf = (value: string) => (value === "" ? undefined : Number(value));

export function CpuField({ value, standard, standardWord, limit, onChange }: NumberProps & { limit?: number }) {
  return (
    <ChoiceField
      label="Processor"
      value={value === undefined ? "" : String(value)}
      standard={standard === undefined ? undefined : typeof standard === "number" ? `${standard} cores` : standard && "the profile’s"}
      standardWord={standardWord}
      options={withCurrent(cpuChoices(CPUS, limit), value).map((count) => ({ value: String(count), label: `${count} cores` }))}
      onChange={(next) => onChange(numberOf(next))}
    />
  );
}

export function MemoryField({ value, standard, standardWord, onChange }: NumberProps) {
  return (
    <ChoiceField
      label="Memory"
      value={value === undefined ? "" : String(value)}
      standard={typeof standard === "number" ? memory(standard) : standard && "the profile’s"}
      standardWord={standardWord}
      options={withCurrent(MEMORY_MIB, value).map((size) => ({ value: String(size), label: memory(size) }))}
      onChange={(next) => onChange(numberOf(next))}
    />
  );
}

interface ScreenProps {
  /** A preset, `custom` for another size, empty when left out. */
  value: string;
  standard?: string;
  custom?: string;
  hint?: string;
  onChange: (value: string) => void;
}

export function ScreenField({ value, standard, custom, hint, onChange }: ScreenProps) {
  const presets: { value: string; label: string; hint?: string }[] = SCREENS.map(({ value, label, hint }) => ({ value, label, hint }));
  const options = custom ? [...presets, { value: "custom", label: "Custom", hint: custom }] : presets;
  return <ChoiceField label="Screen" hint={hint} value={value} standard={standard} options={options} onChange={onChange} />;
}
