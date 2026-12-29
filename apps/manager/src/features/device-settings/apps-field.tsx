// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { cn } from "@/shared/lib/cn";
import { Group } from "./group";

/** "Extra apps" of both dialogs (ADR 0051): apps of the image that a device has only when they are picked. */

interface AppsProps {
  offered: string[];
  picked: string[];
  onChange: (name: string, on: boolean) => void;
}

const titleOf = (name: string) => name.charAt(0).toUpperCase() + name.slice(1).replaceAll("_", " ");

export function AppsField({ offered, picked, onChange }: AppsProps) {
  // One written in the text that the image does not have can still be taken away.
  const names = [...offered, ...picked.filter((name) => !offered.includes(name))];
  if (names.length === 0) return null;
  return (
    <Group label="Extra apps" hint="Phone, messages, contacts, browser, gallery, camera and files are always there.">
      <div className="flex flex-wrap gap-2">
        {names.map((name) => (
          <label
            key={name}
            className={cn(
              "cursor-pointer rounded-full border border-white/[0.12] bg-ink/35 px-3.5 py-1.5 text-[13px] text-text-2 transition-[border-color,background-color] duration-180",
              "hover:bg-white/[0.05] has-checked:border-brand-300/75 has-checked:bg-brand-500/20 has-checked:text-foreground has-focus-visible:shadow-glow",
            )}
          >
            <input type="checkbox" className="sr-only" checked={picked.includes(name)} onChange={(event) => onChange(name, event.target.checked)} />
            {titleOf(name)}
          </label>
        ))}
      </div>
    </Group>
  );
}
