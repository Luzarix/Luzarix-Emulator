// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Popover } from "radix-ui";
import { House } from "lucide-react";
import { plain } from "@/shared/lib/words";
import { cn } from "@/shared/lib/cn";
import { CheckResult } from "./check-result";
import { HOME_LIKE, isHomeLike, longReasons, shortReasons, SYSTEMS } from "./home-like";
import type { Proxy, ProxyCheck } from "./proxies-ipc";
import { ago, failureOf, placeOf, withoutDetail } from "./proxy-view";

/** A cell of the list that opens something. */
export const OPENS = "-mx-2.5 min-h-10 min-w-0 cursor-pointer rounded-[10px] px-2.5 text-left transition-colors hover:bg-white/[0.07] focus-visible:shadow-glow focus-visible:outline-none";

interface ExitProps {
  proxy: Proxy;
  checking: boolean;
  rotating: boolean;
  now: number;
}

/** What the last check found, or what is done now; pressed, everything that the check found. */
export function Exit({ proxy, checking, rotating, now }: ExitProps) {
  const check = proxy.last_check;
  if (rotating || checking) {
    return (
      <p role="status" className="min-w-0 truncate text-brand-300">
        {rotating ? "Changing the exit address…" : "Checking…"}
      </p>
    );
  }
  if (proxy.problem) {
    return (
      <p title={plain(proxy.problem)} className="line-clamp-2 min-w-0 leading-snug text-warning">
        {plain(proxy.problem)}
      </p>
    );
  }
  if (!check) return <p className="min-w-0 text-text-3">Not checked yet</p>;
  return (
    <Popover.Root>
      <Popover.Trigger title={check.ok ? undefined : plain(failureOf(check))} className={cn(OPENS, "tabular-nums data-[state=open]:bg-white/[0.07]")}>
        <Found check={check} when={ago(check.checked_at_ms, now)} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          aria-label="What the last check found"
          align="start"
          sideOffset={6}
          collisionPadding={12}
          className="lx-float z-50 w-[344px] origin-(--radix-popover-content-transform-origin) animate-pop rounded-[16px] p-4 focus:outline-none"
        >
          <CheckResult check={check} />
          <p className="mt-3 text-[12px] text-text-3">Checked {ago(check.checked_at_ms, now)}</p>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function Found({ check, when }: { check: ProxyCheck; when: string }) {
  if (!check.ok) {
    return (
      <>
        <span className="block truncate text-danger-text">{withoutDetail(plain(failureOf(check)))}</span>
        <span className="block truncate text-[12px] text-text-3">{when}</span>
      </>
    );
  }
  return (
    <>
      <span className="flex min-w-0 items-center gap-1.5">
        <span className="truncate">{placeOf(check)}</span>
        {/* In a wide window it has a column of its own. */}
        {isHomeLike(check) && (
          <span title={HOME_LIKE} className="shrink-0 text-success min-[1080px]:hidden">
            <House aria-label="Home-like" className="size-3.5" />
          </span>
        )}
      </span>
      <span className="block truncate text-[12px] text-text-3">{[check.exit_ip, when].filter(Boolean).join(" · ")}</span>
    </>
  );
}

/** Whether the proxy is like the home connection of an Android device, else by what not. */
export function SeenAs({ check }: { check: ProxyCheck | undefined }) {
  const reasons = check ? shortReasons(check) : [];
  if (!check || (!isHomeLike(check) && reasons.length === 0)) return <p className="text-text-3">—</p>;
  if (reasons.length === 0) {
    return (
      <div title={HOME_LIKE} className="min-w-0">
        <p className="flex items-center gap-1.5 text-success">
          <House aria-hidden className="size-3.5 shrink-0" /> Home-like
        </p>
        <p className="truncate text-[12px] text-text-3">{SYSTEMS.linux}</p>
      </div>
    );
  }
  return (
    <div title={longReasons(check).join("\n")} className="min-w-0">
      <p>Not home-like</p>
      <p className="truncate text-[12px] text-text-3 first-letter:uppercase">{reasons.join(", ")}</p>
    </div>
  );
}
