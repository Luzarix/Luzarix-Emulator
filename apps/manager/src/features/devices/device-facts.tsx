// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { HardDrive, Route, Signal, Wifi, WifiOff, Zap } from "lucide-react";
import { plain } from "@/shared/lib/words";
import type { Device } from "@/shared/lib/ipc";
import { memory } from "@/shared/lib/format";
import { cn } from "@/shared/lib/cn";
import { Flag } from "@/shared/ui/flag";
import { startView } from "../device/boot-progress";
import { screenLabel } from "../device-settings/presets";
import { useProxies } from "../proxies/proxies-provider";
import { cardWord } from "../proxies/proxy-view";
import { graphicsLabel } from "./graphics";

/** The middle of a card: what the device is; while it starts or turns off, its first line says what it does. */
export function DeviceFacts({ device }: { device: Device }) {
  const { profile, status } = device;
  const under = status.state === "starting" || status.state === "booting" || status.state === "stopping" ? startView(device).title : null;
  // A start after a failure says more than one line holds.
  const long = under !== null && status.restart !== null;
  return (
    <div className="flex h-11 flex-col justify-between text-[12px] text-text-2">
      {under ? (
        <div role="status">
          <p key={under} className={cn("animate-fade-in text-foreground", long ? "line-clamp-2 leading-snug" : "truncate")}>
            {under}
          </p>
        </div>
      ) : (
        <p className="truncate tabular-nums">
          {screenLabel(profile)} · {profile.cpus} CPU · {memory(profile.memory_mib)}
        </p>
      )}
      {!long && (
        <ul className="flex gap-x-3 overflow-hidden whitespace-nowrap">
          <NetworkFact device={device} />
          <GraphicsFact device={device} />
          {device.prepared && (
            <Fact icon={HardDrive} title="Made from the image's prepared disk" gives>
              Prepared
            </Fact>
          )}
        </ul>
      )}
    </div>
  );
}

interface FactProps {
  icon: React.ComponentType<{ className?: string }>;
  /** A country, whose flag stands in the icon's place. */
  flag?: string;
  title?: string;
  warn?: boolean;
  /** It gives way where the line is too short for all: its end first, its flag last. */
  gives?: boolean;
  children: React.ReactNode;
}

function Fact({ icon: Icon, flag, title, warn, gives, children }: FactProps) {
  return (
    <li title={title} className={cn("inline-flex items-center gap-1.5", gives ? "min-w-4" : "shrink-0", warn && "text-warning")}>
      {flag ? <Flag country={flag} className="shrink-0 text-[13px]" /> : <Icon className={cn("size-3.5 shrink-0", warn ? "text-warning" : "text-text-3")} />}
      <span className="min-w-0 truncate">{children}</span>
    </li>
  );
}

/** How the device draws, once it reported it (ADR 0018); a fallback to the processor is marked, its reason on hover. */
function GraphicsFact({ device }: { device: Device }) {
  const graphics = device.graphics ?? undefined;
  const label = graphicsLabel(graphics);
  if (!graphics || !label) return null;
  const title = graphics.fallback ? plain(`The graphics card was not used: ${graphics.fallback}`) : (graphics.gpu?.name ?? graphics.reason);
  return (
    <Fact icon={Zap} title={title} warn={graphics.fallback !== undefined}>
      {label}
    </Fact>
  );
}

function NetworkFact({ device: { network } }: { device: Device }) {
  const { supported, find } = useProxies();
  if (network.mode === "none") return <Fact icon={WifiOff}>Offline</Fact>;
  const through = cardWord(network, supported ? find : null);
  const own = network.mode === "wifi" ? "Wi-Fi" : `${network.country} · ${network.generation.toUpperCase()}`;
  return (
    <>
      <Fact icon={network.mode === "wifi" ? Wifi : Signal}>{own}</Fact>
      {through && (
        <Fact icon={Route} flag={through.country} title={plain(through.title)} warn={through.warn} gives>
          {through.word}
        </Fact>
      )}
    </>
  );
}
