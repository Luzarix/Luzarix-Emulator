// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { PageBody } from "@/shared/ui/page-body";
import { PageHead } from "@/shared/ui/page-head";
import { PhoneFrame } from "./device-phone";
import { lastCount } from "./last-count";
import { MANY } from "./use-narrowing";

/** A line of text that is not there yet. */
function Line({ className }: { className: string }) {
  return <span className={cn("block h-2.5 rounded-full bg-white/[0.07]", className)} />;
}

/** While the service is asked for the first time: the page in the form it will have, so that nothing jumps. */
export function LoadingDevices() {
  const [count] = React.useState(() => lastCount(window.localStorage));
  return (
    <section className="flex h-full flex-col">
      <PageHead title="Devices" tools={count >= MANY && <Tools />}>
        {count < MANY && <Line className="w-24 animate-fade-in [animation-delay:250ms]" />}
      </PageHead>
      <PageBody>
        <div role="status" aria-label="Loading the devices" className="grid animate-fade-in grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-4 [animation-delay:250ms]">
          {Array.from({ length: count }, (_, index) => (
            <Place key={index} />
          ))}
        </div>
      </PageBody>
    </section>
  );
}

/** Where the states and the search will be. */
function Tools() {
  return (
    <span className="flex h-9 flex-1 animate-fade-in items-center gap-7 pl-3 [animation-delay:250ms]">
      <Line className="w-10" />
      <Line className="w-20" />
      <Line className="w-20" />
      <span className="ml-auto h-9 w-[300px] rounded-[12px] border border-white/[0.07]" />
    </span>
  );
}

/** The place of a device card. */
function Place() {
  return (
    <div aria-hidden className="lx-skeleton flex h-[236px] items-center gap-4 rounded-[22px] border border-white/[0.06] p-4 pl-5">
      <span className="grid w-[116px] shrink-0 place-items-center opacity-45">
        <PhoneFrame width={1080} height={2400} box={[116, 200]} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col self-stretch">
        <Line className="mt-[11px] w-16" />
        <Line className="mt-6 h-3.5 w-32" />
        <Line className="mt-3 w-20" />
        <Line className="mt-6 w-40 max-w-full" />
        <span className="mt-auto h-8 w-[84px] rounded-full bg-white/[0.05]" />
      </span>
    </div>
  );
}
