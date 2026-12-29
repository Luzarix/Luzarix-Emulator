// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { plain } from "@/shared/lib/words";
import type { Graphics, HostCheck } from "@/shared/lib/ipc";
import { hostGraphicsLine } from "../devices/graphics";
import { CardField, ChoiceField } from "./group";

const GRAPHICS: { value: Graphics; label: string; says: string }[] = [
  { value: "auto", label: "Automatic", says: "The graphics card when it can draw Android, otherwise the processor." },
  { value: "gpu", label: "Graphics card", says: "Smooth and light on the processor; needs a graphics card with Vulkan." },
  { value: "guest-cpu", label: "Processor", says: "Works on any computer; uses the device's processor cores to draw." },
];
const HOST_CPU = { value: "host-cpu", label: "This computer's processor", says: "The card's way of drawing, without a card." };

/** The choice in one word: `Automatic`. */
export const graphicsWord = (value: Graphics) => [...GRAPHICS, HOST_CPU].find((item) => item.value === value)?.label ?? "Automatic";

interface GraphicsProps {
  value: string;
  host: HostCheck | null;
  onChange: (value: string) => void;
}

const offeredWith = (value: string) => (value === "host-cpu" ? [...GRAPHICS, HOST_CPU] : GRAPHICS);

/** One line of choices (a new device). */
export function GraphicsField({ value, host, onChange }: GraphicsProps) {
  const offered = offeredWith(value);
  // What the chosen one means; what "Automatic" gives here follows it.
  const hint = plain([offered.find((item) => item.value === value)?.says, hostGraphicsLine(host)].filter(Boolean).join(" "));
  return <ChoiceField label="Graphics" hint={hint} value={value} options={offered.map(({ value, label }) => ({ value, label }))} onChange={onChange} />;
}

/** A card for each choice (the settings of a device); "Automatic" is written by leaving the member out. */
export function GraphicsCards({ value, host, onChange }: GraphicsProps) {
  return <CardField label="Graphics" hint={plain(hostGraphicsLine(host) ?? "")} value={value} standard="auto" options={offeredWith(value)} onChange={onChange} />;
}
