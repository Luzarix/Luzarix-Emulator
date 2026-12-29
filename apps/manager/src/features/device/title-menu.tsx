// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { ChevronDown, FileArchive, Moon } from "lucide-react";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/shared/ui/menu";

interface TitleMenuProps {
  name: string;
  onOpen: (open: boolean) => void;
  onDiagnose: () => void;
  /** Set while the device runs; `blocked`: why it cannot sleep. */
  sleep?: { blocked: string | null; busy: boolean; run: () => void };
}

/** The device's name in the title bar, with what else can be done with the device. */
export function TitleMenu({ name, onOpen, onDiagnose, sleep }: TitleMenuProps) {
  return (
    <Menu onOpenChange={onOpen}>
      <MenuTrigger
        title={name}
        className="flex h-8 min-w-0 cursor-pointer items-center gap-1 rounded-[9px] px-1.5 text-[13px] font-medium transition-colors hover:bg-white/[0.08] focus-visible:shadow-glow focus-visible:outline-none data-[state=open]:bg-white/[0.08]"
      >
        <span className="truncate">{name}</span>
        <ChevronDown aria-hidden className="size-3.5 shrink-0 text-text-2" />
      </MenuTrigger>
      <MenuContent align="start">
        {sleep && (
          <>
            <MenuItem disabled={sleep.busy || sleep.blocked !== null} onSelect={sleep.run}>
              <Moon /> Sleep
            </MenuItem>
            {sleep.blocked && <p className="px-2.5 pb-1.5 text-[12px] leading-snug text-text-2">{sleep.blocked}</p>}
          </>
        )}
        <MenuItem onSelect={onDiagnose}>
          <FileArchive /> Diagnostic file…
        </MenuItem>
      </MenuContent>
    </Menu>
  );
}
