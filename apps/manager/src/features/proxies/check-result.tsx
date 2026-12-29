// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Globe, House, TriangleAlert } from "lucide-react";
import { plain } from "@/shared/lib/words";
import { cn } from "@/shared/lib/cn";
import { Badge } from "@/shared/ui/badge";
import { Flag } from "@/shared/ui/flag";
import { HueIcon } from "@/shared/ui/hue";
import { homeLikeLine, isHomeLike, longReasons, SYSTEMS } from "./home-like";
import type { ProxyCheck } from "./proxies-ipc";
import { failureOf, placeOf } from "./proxy-view";

/** All that a check found: where the internet sees the proxy, what it carries, and what apps can tell by it.
 *  `named`: in a device's dialog, where the flag, the place and the latency stand right above it and the time zone below. */
export function CheckResult({ check, named, className }: { check: ProxyCheck; named?: boolean; className?: string }) {
  return (
    <div className={cn("@container flex flex-col gap-3 text-[13px]", className)}>
      {check.ok ? <Works check={check} named={named} /> : <Remark icon={<TriangleAlert className="text-danger-text" />} title="Does not work" lines={[`${plain(failureOf(check))}.`]} />}
    </div>
  );
}

function Works({ check, named }: { check: ProxyCheck; named?: boolean }) {
  const facts = [
    { label: "Address", value: named && (check.exit_ip ?? "Could not be learnt") },
    { label: "Network", value: check.network },
    { label: "Leaves by", value: check.system && SYSTEMS[check.system] },
    { label: "Time zone", value: !named && check.time_zone?.replaceAll("_", " ") },
    { label: "UDP", value: check.udp ? "Carried" : "Not carried" },
  ];
  return (
    <>
      {!named && <Head check={check} />}
      <dl className={cn("grid gap-x-6 gap-y-1 text-[12px] leading-5 @[440px]:grid-cols-2", !named && "border-t border-white/[0.08] pt-2.5")}>
        {facts.map(
          ({ label, value }) =>
            value && (
              <div key={label} className="flex min-w-0 gap-3">
                <dt className="w-16 shrink-0 text-text-3">{label}</dt>
                <dd title={value} className="min-w-0 truncate">
                  {value}
                </dd>
              </div>
            ),
        )}
      </dl>
      <Verdict check={check} />
    </>
  );
}

/** Where it comes out, and how long it takes to get there. */
function Head({ check }: { check: ProxyCheck }) {
  return (
    <div className="flex items-center gap-3">
      <HueIcon hue="quiet">{check.country ? <Flag country={check.country} className="text-[22px]" /> : <Globe />}</HueIcon>
      <div className="min-w-0 flex-1">
        <p title={placeOf(check)} className="truncate font-medium">
          {placeOf(check)}
        </p>
        <p className="cursor-text truncate text-[12px] text-text-2 tabular-nums select-text">{check.exit_ip ?? "Its exit address could not be learnt"}</p>
      </div>
      <Badge hue="success">{check.latency_ms === undefined ? "Works" : `Works · ${check.latency_ms} ms`}</Badge>
    </div>
  );
}

/** Whether it is like the connection of a device at home, and by what not. Nothing where the check could not tell. */
function Verdict({ check }: { check: ProxyCheck }) {
  if (isHomeLike(check)) return <Remark icon={<House className="text-success" />} title="Home-like" lines={[homeLikeLine(check)]} />;
  const reasons = longReasons(check);
  if (reasons.length === 0) return null;
  return <Remark icon={<TriangleAlert className="text-warning" />} title="Not home-like" lines={reasons} />;
}

function Remark({ icon, title, lines }: { icon: React.ReactNode; title: string; lines: string[] }) {
  return (
    <div className="flex gap-2.5 [&_svg]:mt-0.5 [&_svg]:size-4 [&_svg]:shrink-0">
      {icon}
      <div className="min-w-0 cursor-text select-text">
        <p className="font-medium">{title}</p>
        {lines.map((line) => (
          <p key={line} className="mt-0.5 text-[12px] leading-[18px] break-words text-text-2">
            {line}
          </p>
        ))}
      </div>
    </div>
  );
}
