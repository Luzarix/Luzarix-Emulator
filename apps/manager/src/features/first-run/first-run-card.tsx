// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Check, CloudOff, Download, RotateCw } from "lucide-react";
import type { CatalogItem } from "@/shared/lib/ipc";
import { bytes, capitalized } from "@/shared/lib/format";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { CardLight, HueIcon } from "@/shared/ui/hue";
import { Rows } from "@/shared/ui/panel";
import { Stage } from "@/shared/ui/progress";
import { ImportButton } from "../images/import-button";
import { isPulling, itemName, remaining, type ItemState } from "./pull-state";
import type { FirstRunControl } from "./use-first-run";

const STAGES = { manifest: "Reading the file list", download: "Downloading", unpack: "Unpacking", install: "Installing" };

/** Shown while no runtime or no image is installed: what will be downloaded and from where, one button, progress.
 *  Without a release to download from, the import of the user's own image. */
export function FirstRunCard({ control }: { control: FirstRunControl }) {
  const { plan, states, running, checking, download, cancel, retry } = control;
  if (!plan || (!plan.needs_runtime && !plan.needs_image)) return null;
  const missing = [plan.needs_runtime && "the device runtime", plan.needs_image && "an Android image"].filter(Boolean).join(" and ");
  const left = remaining(plan.items, states);
  const busy = running || isPulling(states);
  const failed = left.some((item) => ["failed", "cancelled"].includes(states[itemName(item)]?.status ?? ""));
  const size = left.reduce((sum, item) => sum + item.download_bytes, 0);

  return (
    <section aria-label="First start" className="group/lit lx-panel relative mb-5 flex animate-rise flex-col gap-5 overflow-hidden rounded-[24px] p-6 text-[13px]">
      <CardLight className="-top-40 -left-24 size-96" />
      <div className="relative flex items-start gap-4">
        <HueIcon size="lg">{plan.unreachable ? <CloudOff /> : <Download />}</HueIcon>
        <div className="min-w-0">
          <h2 className="lx-heading-fade text-[22px] leading-8 font-semibold tracking-[-0.02em]">{plan.unreachable ? "Nothing to download yet" : "Get what devices need"}</h2>
          <p className="mt-0.5 text-text-2">Devices need {missing}.</p>
        </div>
      </div>

      {plan.unreachable ? (
        <div className="relative flex flex-col gap-1.5 rounded-[16px] border border-white/[0.1] bg-ink/35 px-4 py-3.5 text-text-2">
          <p>There is no release to download from yet, or the address cannot be reached.</p>
          <p className="font-mono text-[12px] break-all">{plan.unreachable.address}</p>
          <p className="text-[12px] first-letter:uppercase">{plain(plan.unreachable.message)}</p>
        </div>
      ) : (
        <>
          {plan.items.length > 0 && (
            <Rows>
              {plan.items.map((item) => (
                <Item key={itemName(item)} item={item} state={states[itemName(item)]} onCancel={cancel} />
              ))}
            </Rows>
          )}
          {plan.problems.length > 0 && (
            <Alert tone="warning">
              {plan.problems.map((problem) => (
                <p key={problem}>{plain(problem)}</p>
              ))}
            </Alert>
          )}
        </>
      )}

      <div className="relative flex flex-wrap items-center gap-x-4 gap-y-3">
        {plan.unreachable || plan.items.length === 0 ? (
          <Button variant="secondary" onClick={retry} disabled={checking}>
            <RotateCw className={checking ? "animate-spin" : undefined} /> Check again
          </Button>
        ) : (
          <Button size="lg" onClick={() => void download()} disabled={busy || left.length === 0}>
            <Download /> {busy ? "Downloading…" : `${failed ? "Try again" : "Download"} · ${bytes(size)}`}
          </Button>
        )}
        {plan.needs_image && !busy && (
          <>
            <span className="text-text-2">or use your own Android build</span>
            <ImportButton images={[]} variant="secondary" />
          </>
        )}
      </div>
      {!plan.unreachable && plan.items.length > 0 && (
        <p className="relative -mt-1 text-[12px] text-text-3">
          Release {plan.release} from <span className="font-mono break-all">{plan.source}</span>
        </p>
      )}
    </section>
  );
}

function Item({ item, state, onCancel }: { item: CatalogItem; state?: ItemState; onCancel: (item: string) => void }) {
  const title = item.kind === "runtime" ? "Device runtime" : `Android ${item.android ?? ""} image`;
  const progress = state?.status === "pulling" ? state.progress : null;
  return (
    <li className="flex flex-col gap-2.5 px-4 py-3.5">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <p className="font-medium">
            {title} <span className="text-text-3">{item.version}</span>
          </p>
          <p className="mt-0.5 text-[12px] text-text-2">
            {bytes(item.download_bytes)} to download · {bytes(item.size_bytes)} installed
          </p>
        </div>
        {state?.status === "pulling" && (
          <Button size="sm" variant="ghost" onClick={() => onCancel(itemName(item))}>
            Cancel
          </Button>
        )}
        {state?.status === "done" && (
          <Badge hue="success">
            <Check /> Installed
          </Badge>
        )}
      </div>
      {state?.status === "pulling" && (
        <Stage
          text={
            progress
              ? `${STAGES[progress.stage]} · ${progress.percent}%${progress.stage === "download" ? ` · ${bytes(progress.bytes)} of ${bytes(progress.total)}` : ""}`
              : state.elsewhere
                ? "Already being downloaded"
                : "Starting…"
          }
          percent={progress?.percent ?? null}
        />
      )}
      {state?.status === "cancelled" && <p className="text-[12px] text-text-2">Cancelled. What was downloaded is kept.</p>}
      {state?.status === "failed" && (
        <div role="alert" className="text-[12px] leading-snug text-danger-text">
          <p>{capitalized(plain(state.message))}</p>
          {state.address && <p className="font-mono break-all">{state.address}</p>}
        </div>
      )}
    </li>
  );
}
