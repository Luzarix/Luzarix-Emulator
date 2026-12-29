// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Layer } from "@/shared/lib/ipc";
import { Field, Select } from "@/shared/ui/field";

/** A layer of the user's own recipe for a new device; hidden while there is none. */
export function OwnImageChoice({ layers, value, onChange }: { layers: Layer[]; value: string; onChange: (layer: string) => void }) {
  if (!layers.length) return null;
  return (
    <Field label="Your own image" hint="Its apps, files and settings, over the Android image above.">
      <Select value={value} onChange={(event) => onChange(event.target.value)}>
        <option value="">None</option>
        {layers.map((layer) => (
          <option key={layer.id} value={layer.id}>
            {layer.name}
          </option>
        ))}
      </Select>
    </Field>
  );
}
