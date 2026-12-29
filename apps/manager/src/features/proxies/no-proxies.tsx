// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Plus, Route } from "lucide-react";
import { Button } from "@/shared/ui/button";
import { HueIcon } from "@/shared/ui/hue";

/** The page before the first proxy: what it is for and the way on. */
export function NoProxies({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="grid min-h-[calc(100vh-210px)] animate-rise place-items-center pb-20">
      <div className="flex max-w-[460px] flex-col items-center text-center">
        <span className="relative mb-6 grid place-items-center">
          <span aria-hidden className="lx-soft-light absolute -inset-32 [--lx-light:rgba(74,120,255,.4)]" />
          <HueIcon size="lg" className="relative size-16 rounded-[20px] [&_svg]:size-7">
            <Route />
          </HueIcon>
        </span>
        <h2 className="lx-heading-fade relative text-[32px] leading-10 font-semibold tracking-[-0.03em]">Add your proxies</h2>
        <p className="relative mt-2 max-w-[410px] text-[14px] leading-relaxed text-text-2">
          Paste them once, see which ones work and where the internet sees them, and give each device its own way out.
        </p>
        <Button variant="light" size="lg" className="mt-6" onClick={onAdd}>
          <Plus /> Add proxies
        </Button>
      </div>
    </div>
  );
}
