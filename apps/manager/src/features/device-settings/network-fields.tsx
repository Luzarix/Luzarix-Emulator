// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import type { Country } from "@/shared/lib/ipc";
import { Field, Select } from "@/shared/ui/field";
import { ChoiceField, NamedField } from "./group";
import { GENERATIONS } from "./presets";

const MODES = [
  { value: "wifi", label: "Wi-Fi", hint: "own network name" },
  { value: "mobile", label: "Mobile", hint: "SIM of an operator" },
  { value: "none", label: "Offline", hint: "no network" },
];

interface NetworkProps {
  /** Empty: the member is left out (Wi-Fi). */
  mode: string;
  /** Wi-Fi is written by leaving the member out (the settings of a device). */
  omits?: boolean;
  country: string;
  operator: string;
  generation: string;
  countries: Country[];
  /** A generation may be left out (the settings of a device). */
  anyGeneration?: boolean;
  onMode: (mode: string) => void;
  onCountry: (country: string) => void;
  onOperator: (operator: string) => void;
  onGeneration: (generation: string) => void;
}

/** The network and the proxy side by side where there is room; what they say more takes the whole width under them. */
export function Connection({ children }: { children: React.ReactNode }) {
  return (
    <div className="@container">
      <div className="grid grid-flow-dense items-start gap-4 @[640px]:grid-cols-2">{children}</div>
    </div>
  );
}

export function NetworkFields(props: NetworkProps) {
  const operators = props.countries.find((item) => item.code === props.country)?.operators ?? [];
  return (
    <>
      {props.omits ? (
        <NamedField label="Network" value={props.mode} standard="wifi" options={MODES} onChange={props.onMode} />
      ) : (
        <ChoiceField label="Network" value={props.mode} options={MODES} onChange={props.onMode} />
      )}
      {props.mode === "mobile" && (
        <div className="col-span-full grid animate-fade-in grid-cols-[1.2fr_1.2fr_0.8fr] gap-3">
          <Field label="Country">
            <Select value={props.country} onChange={(event) => props.onCountry(event.target.value)}>
              {!props.countries.some((item) => item.code === props.country) && <option value={props.country}>{props.country}</option>}
              {props.countries.map((item) => (
                <option key={item.code} value={item.code}>
                  {item.name}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Operator">
            <Select value={props.operator} onChange={(event) => props.onOperator(event.target.value)}>
              <option value="">Any (random)</option>
              {props.operator && !operators.some((item) => item.code === props.operator) && <option value={props.operator}>{props.operator}</option>}
              {operators.map((item) => (
                <option key={item.code} value={item.code}>
                  {item.name}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Generation">
            <Select value={props.generation} onChange={(event) => props.onGeneration(event.target.value)}>
              {props.anyGeneration && <option value="">Newest</option>}
              {GENERATIONS.map((value) => (
                <option key={value} value={value}>
                  {value.toUpperCase()}
                </option>
              ))}
            </Select>
          </Field>
        </div>
      )}
    </>
  );
}
