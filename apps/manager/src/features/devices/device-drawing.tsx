// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Cpu, Layers, MemoryStick, Route, Signal, Smartphone, Wifi, WifiOff } from "lucide-react";
import { memory } from "@/shared/lib/format";
import { Flag } from "@/shared/ui/flag";
import { Logo } from "@/shared/ui/logo";
import { useProxies } from "../proxies/proxies-provider";
import { titleOf } from "../proxies/proxy-view";
import { PhoneFrame } from "./device-phone";
import { imageName } from "./summary";
import type { DeviceDraftControl } from "./use-device-draft";

const NETWORKS = { wifi: { icon: Wifi, word: "Wi-Fi" }, mobile: { icon: Signal, word: "Mobile" }, none: { icon: WifiOff, word: "Offline" } } as const;
/** The largest screen offered (the tablet) is as wide as it; a phone as high. */
const BOX: [number, number] = [150, 270];

/** The device as it is chosen now, beside the choices: its outline changes with the screen. */
export function DeviceDrawing({ draft }: { draft: DeviceDraftControl }) {
  const { screen, automatic, network } = draft;
  const net = NETWORKS[network.mode];
  const { find } = useProxies();
  const proxy = network.mode === "none" ? undefined : find(network.proxy || undefined);
  const cpus = draft.cpus ?? automatic.cpus;
  const size = draft.memoryMib ?? automatic.memory_mib;
  return (
    <aside className="relative flex w-[272px] shrink-0 flex-col items-center justify-center gap-6 py-5 overflow-hidden border-r border-white/[0.08] bg-canvas max-[840px]:hidden">
      <span aria-hidden className="absolute inset-0 bg-[radial-gradient(90%_60%_at_50%_0%,rgba(46,91,240,.42),transparent_70%),radial-gradient(80%_50%_at_100%_100%,rgba(123,92,255,.2),transparent_70%)]" />
      <div className="relative grid h-[270px] w-full shrink-0 place-items-center">
        <span aria-hidden className="lx-soft-light absolute size-[300px] [--lx-light:rgba(74,120,255,.5)]" />
        <PhoneFrame key={`${screen.width}x${screen.height}`} width={screen.width} height={screen.height} box={BOX} className="animate-pop">
          <span className="absolute inset-0 grid place-items-center bg-[radial-gradient(120%_70%_at_20%_0%,#2e5bf0,#12266e_46%,var(--lx-abyss))]">
            <Logo className="size-10 rounded-[11px] shadow-[0_0_34px_-4px_rgba(91,140,255,.9)]" />
          </span>
        </PhoneFrame>
      </div>
      <div className="relative w-full px-5">
        <p className="truncate text-center text-[15px] font-semibold tracking-tight">{draft.name.trim() || "Without a name"}</p>
        <ul className="mt-3 grid gap-2 rounded-[14px] border border-white/[0.09] bg-ink/45 px-3.5 py-3 text-[12px] text-text-2">
          <Fact icon={Layers}>{imageName(draft.image, draft.images) || "No image"}</Fact>
          <Fact icon={Smartphone}>
            {screen.width} × {screen.height}
          </Fact>
          {cpus !== undefined && <Fact icon={Cpu}>{cpus} cores</Fact>}
          {size !== undefined && <Fact icon={MemoryStick}>{memory(size)} of memory</Fact>}
          <Fact icon={net.icon}>{net.word}</Fact>
          {proxy && (
            <Fact icon={Route} flag={proxy.last_check?.ok ? proxy.last_check.country : undefined}>
              {titleOf(proxy)}
            </Fact>
          )}
        </ul>
      </div>
    </aside>
  );
}

/** `flag`: a country, whose flag stands in the icon's place. */
function Fact({ icon: Icon, flag, children }: { icon: React.ComponentType<{ className?: string }>; flag?: string; children: React.ReactNode }) {
  return (
    <li className="flex min-w-0 items-center gap-2.5 tabular-nums">
      {flag ? <Flag country={flag} className="-mx-px w-4 shrink-0 text-[13px]" /> : <Icon className="size-3.5 shrink-0 text-brand-300" />}
      <span className="truncate">{children}</span>
    </li>
  );
}
