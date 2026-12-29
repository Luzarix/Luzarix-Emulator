// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Plus } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { Button } from "@/shared/ui/button";
import { PhoneFrame } from "./device-phone";
import { WALLPAPERS } from "./wallpapers";

/** The place of the next device, after the last one. */
export function NextPlace({ onCreate }: { onCreate: () => void }) {
  return (
    <button
      type="button"
      onClick={onCreate}
      className="group flex min-h-[236px] animate-rise cursor-pointer flex-col items-center justify-center gap-3 rounded-[22px] border-2 border-dashed border-brand-400/35 bg-canvas/40 text-[13px] text-text-2 transition-[border-color,background-color,color] duration-180 ease-lx-soft hover:border-brand-400/80 hover:bg-brand-500/10 hover:text-foreground focus-visible:shadow-glow focus-visible:outline-none"
    >
      <span className="grid size-11 place-items-center rounded-[14px] border-2 border-dashed border-brand-400/50 text-brand-300 transition-[background-color,color,border-color] duration-180 group-hover:border-solid group-hover:bg-brand-500 group-hover:text-white">
        <Plus className="size-5" />
      </span>
      <span>
        <span className="block font-medium text-foreground">Add a device</span>
        <span className="mt-0.5 block text-[12px]">Own disk, network and look</span>
      </span>
    </button>
  );
}

/** Three phones over the planet's edge: what this program makes. */
function Phones() {
  return (
    <span aria-hidden className="relative mb-7 flex items-end [@media(max-height:680px)]:-my-3 [@media(max-height:680px)]:scale-[.8] justify-center">
      <span className="lx-soft-light absolute -inset-x-36 -inset-y-16 [--lx-light:rgba(74,120,255,.5)]" />
      <Phone wallpaper="aurora" box={[74, 148]} className="-mr-4 -rotate-6 opacity-75" />
      <Phone wallpaper="eclipse" box={[92, 184]} className="z-10" />
      <Phone wallpaper="flow" box={[74, 148]} className="-ml-4 rotate-6 opacity-75" />
    </span>
  );
}

function Phone({ wallpaper, box, className }: { wallpaper: string; box: [number, number]; className: string }) {
  return (
    <span className={`relative ${className}`}>
      <PhoneFrame width={1080} height={2160} box={box} className="shadow-[0_24px_50px_-18px_rgba(3,6,20,1),0_0_0_1px_rgba(3,6,20,.9)]">
        <img src={WALLPAPERS[wallpaper].preview} alt="" draggable={false} className="size-full object-cover" />
      </PhoneFrame>
    </span>
  );
}

/** The page before the first device. `quiet`: something above it has to be done first. */
export function NoDevices({ quiet, hasImages, onCreate, onOpenImages }: { quiet: boolean; hasImages: boolean; onCreate: () => void; onOpenImages: () => void }) {
  return (
    <div className={cn("grid animate-rise place-items-center", quiet ? "pt-8" : "min-h-[calc(100vh-210px)] pb-20")}>
      <div className="flex max-w-[460px] flex-col items-center text-center">
        {!quiet && <Phones />}
        <h2 className={cn("lx-heading-fade font-semibold tracking-[-0.03em]", quiet ? "text-[20px]" : "text-[32px] leading-10")}>{hasImages ? "Create your first device" : "First, an Android image"}</h2>
        <p className="mt-2 max-w-[400px] text-[14px] leading-relaxed text-text-2">
          {hasImages
            ? "Each device is a separate Android phone with its own disk, network, identity and look."
            : "No Android image is installed yet. Import one, and devices can be made from it."}
        </p>
        <Button variant={quiet ? "secondary" : "light"} size={quiet ? "md" : "lg"} className="mt-6" onClick={hasImages ? onCreate : onOpenImages}>
          {hasImages ? (
            <>
              <Plus /> New device
            </>
          ) : (
            "Open Images"
          )}
        </Button>
      </div>
    </div>
  );
}
