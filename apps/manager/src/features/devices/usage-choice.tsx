// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Bot, FlaskConical, Gauge, Leaf, Smartphone } from "lucide-react";
import type { ProfileInfo } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import { arrowChoice } from "@/shared/ui/arrow-choice";
import { Badge } from "@/shared/ui/badge";
import { HueIcon, type Hue } from "@/shared/ui/hue";
import { Group } from "../device-settings/group";
import { USAGE_TEXT } from "../device-settings/usage";

const LOOKS: Record<string, { icon: React.ComponentType; hue: Hue }> = {
  minimal: { icon: Leaf, hue: "success" },
  automation: { icon: Bot, hue: "cyan" },
  testing: { icon: FlaskConical, hue: "violet" },
  performance: { icon: Gauge, hue: "warning" },
};

/** "Profile" of the create dialog; hidden when the service has no `profiles.list`. `standard`: the one a
 *  device gets when none is chosen. */
export function UsageChoice({ profiles, standard, value, onChoose }: { profiles: ProfileInfo[]; standard: string; value: string | null; onChoose: (id: string) => void }) {
  if (profiles.length === 0) return null;
  const ids = profiles.map(({ id }) => id);
  // While nothing is chosen, the standard one holds.
  const held = value ?? standard;
  return (
    <Group label="Profile" aside="Sets the values below; each can still be changed">
      <div className="@container">
        <div role="radiogroup" aria-label="Profile" onKeyDown={arrowChoice(ids, held, onChoose)} className="grid grid-cols-2 gap-2 @[640px]:grid-cols-4">
          {profiles.map(({ id }) => {
            const { icon: Icon, hue } = LOOKS[id] ?? { icon: Smartphone, hue: "brand" };
            const chosen = held === id;
            return (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={chosen}
                tabIndex={chosen || (!ids.includes(held) && id === ids[0]) ? 0 : -1}
                onClick={() => onChoose(id)}
                className={cn(
                  "grid cursor-pointer grid-cols-[auto_1fr] grid-rows-[auto_1fr] items-start gap-x-2.5 rounded-[14px] border px-2.5 py-2.5 text-left text-[13px] transition-[border-color,background-color,box-shadow] duration-180 ease-lx focus-visible:shadow-glow focus-visible:outline-none",
                  chosen ? "border-brand-300 bg-brand-500/22 shadow-[0_0_26px_-10px_rgba(91,140,255,.95)]" : "border-white/[0.12] bg-white/[0.03] hover:border-white/25 hover:bg-white/[0.06]",
                )}
              >
                {/* Four in a row are narrow: the sentence then goes under the icon as well. */}
                <HueIcon hue={hue} className="row-span-2 @[640px]:row-span-1">
                  <Icon />
                </HueIcon>
                <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 font-medium @[640px]:self-center">
                  {USAGE_TEXT[id]?.label ?? id}
                  {value === null && id === standard && <Badge className="h-[18px] px-1.5 text-[10.5px]">Default</Badge>}
                </span>
                <span className="mt-0.5 block min-w-0 text-[12px] leading-snug text-text-2 @[640px]:col-span-2 @[640px]:mt-2">{USAGE_TEXT[id]?.hint}</span>
              </button>
            );
          })}
        </div>
      </div>
    </Group>
  );
}
