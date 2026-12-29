// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Working } from "@/shared/ui/working";
import { CheckControl } from "./check-control";
import { CheckResult } from "./check-result";
import { proxiesIpc, type ProxyCheck } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";

type Outcome = { state: "none" } | { state: "running" } | { state: "found"; check: ProxyCheck } | { state: "refused"; why: string };

/** The check of a proxy that is not in the list. What it found belongs to the address and the service it was made with. */
function useCheckFirst(url: string | null) {
  const { service } = useProxies();
  const [last, setLast] = React.useState<{ of: string; outcome: Outcome }>({ of: "", outcome: { state: "none" } });
  const asked = `${service} ${url}`;
  const check = async () => {
    if (!url) return;
    setLast({ of: asked, outcome: { state: "running" } });
    const outcome = await proxiesIpc.checkUrl(url, service).then(
      (found): Outcome => ({ state: "found", check: found }),
      (cause): Outcome => ({ state: "refused", why: errorMessage(cause) }),
    );
    setLast((now) => (now.of === asked ? { of: asked, outcome } : now));
  };
  const outcome: Outcome = last.of === asked ? last.outcome : { state: "none" };
  return { outcome, check };
}

/** Tells whether a proxy works before it is added; nothing of it is kept. `url`: `null` while there is none. */
export function CheckFirst({ url }: { url: string | null }) {
  const { outcome, check } = useCheckFirst(url);
  const { state } = outcome;
  const box = React.useRef<HTMLElement>(null);
  // In a low window what it found would stand below the edge.
  React.useEffect(() => {
    if (state === "found" || state === "refused") box.current?.scrollIntoView({ block: "nearest" });
  }, [state]);
  return (
    <section ref={box} aria-label="Check before adding" className="flex scroll-mb-5 flex-col gap-3.5 rounded-[16px] border border-white/[0.1] bg-ink/35 p-3.5">
      <div className="flex items-center justify-between gap-4">
        {state === "running" ? (
          <Working>Checking…</Working>
        ) : (
          <div className="min-w-0">
            <p className="text-[13px] font-medium">{state === "none" ? "Check it before adding" : "What the check found"}</p>
            {state === "none" && <p className="text-[12px] leading-snug text-text-3">Where it comes out and how quick it is.</p>}
          </div>
        )}
        <CheckControl label={state === "none" || state === "running" ? "Check" : "Check again"} disabled={!url || state === "running"} onCheck={() => void check()} />
      </div>
      {outcome.state === "found" && <CheckResult check={outcome.check} className="animate-fade-in" />}
      {outcome.state === "refused" && <Alert tone="danger">{outcome.why}</Alert>}
    </section>
  );
}
