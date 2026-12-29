// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Trash2 } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { bytes } from "@/shared/lib/format";
import { errorMessage } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input } from "@/shared/ui/field";
import { Rows } from "@/shared/ui/panel";
import { Working } from "@/shared/ui/working";
import { savedIpc, type Snapshot } from "./saved-ipc";
import { useSaved } from "./saved-provider";
import { freeName, nameProblem, stepText } from "./saving";

export interface SnapshotsTarget {
  id: string;
  name: string;
  running: boolean;
}

interface Question {
  step: "save" | "load" | "delete";
  name: string;
}

/** The snapshots of one device; mounted while open, and it may be closed while a call goes on. */
export function SnapshotsDialog({ device, onClose }: { device: SnapshotsTarget; onClose: () => void }) {
  const { jobs, changed, refusals, snapshot } = useSaved();
  const [list, setList] = React.useState<Snapshot[] | null>(null);
  const [error, setError] = React.useState("");
  const [typed, setTyped] = React.useState<string | null>(null);
  const [question, setQuestion] = React.useState<Question | null>(null);
  const job = jobs.get(device.id);
  const blocked = device.running ? (refusals.get(device.id) ?? null) : null;
  const name = typed ?? freeName((list ?? []).map((item) => item.name));
  const wrong = nameProblem(name);

  React.useEffect(() => {
    let current = true;
    savedIpc.list(device.id).then(
      (found) => current && (setList(found), setError("")),
      (cause) => current && setError(errorMessage(cause)),
    );
    return () => void (current = false);
  }, [device.id, changed]);

  const go = ({ step, name }: Question) => {
    setQuestion(null);
    setTyped(null);
    snapshot(device, step, name);
  };
  const save = () => {
    if (list?.some((item) => item.name === name)) setQuestion({ step: "save", name });
    else go({ step: "save", name });
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`${device.name} — snapshots`}
      description="The device kept under a name, to come back to as often as you like."
      notice={error && !question && <Alert tone="danger">{error}</Alert>}
      footer={question ? <Answer question={question} onBack={() => setQuestion(null)} onYes={() => go(question)} /> : undefined}
    >
      {question ? (
        <p className="text-[13px] leading-relaxed text-text-2">{warning(question, device.running)}</p>
      ) : (
        <div className="flex flex-col gap-4">
          <form
            className="flex items-end gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              save();
            }}
          >
            <Field label="Keep it as it is now" className="flex-1" hint={blocked ?? wrong ?? undefined}>
              <Input aria-label="Name of the snapshot" value={name} onChange={(event) => setTyped(event.target.value)} />
            </Field>
            <Button type="submit" className={cn((blocked ?? wrong) && "mb-6")} disabled={job !== undefined || list === null || wrong !== null || blocked !== null}>
              Save now
            </Button>
          </form>
          {job && <Working>{stepText(job.step)} You can close this; the result comes as a message.</Working>}
          <Kept list={list} busy={job !== undefined} onAsk={setQuestion} />
        </div>
      )}
    </Dialog>
  );
}

function warning({ step, name }: Question, running: boolean): string {
  if (step === "save") return `The snapshot “${name}” is there already. Saving replaces it.`;
  if (step === "delete") return `The snapshot “${name}” is deleted for good.`;
  const lost = `The device's present disk is replaced by the one of “${name}”: everything done since then is lost.`;
  return running ? `${lost} The device stops for it and starts again.` : lost;
}

function Answer({ question, onBack, onYes }: { question: Question; onBack: () => void; onYes: () => void }) {
  const yes = { save: "Replace", load: "Load", delete: "Delete" }[question.step];
  return (
    <>
      <Button variant="ghost" onClick={onBack}>
        Back
      </Button>
      <Button variant="destructive" onClick={onYes}>
        {yes}
      </Button>
    </>
  );
}

function Kept({ list, busy, onAsk }: { list: Snapshot[] | null; busy: boolean; onAsk: (question: Question) => void }) {
  if (!list) return <div role="status" aria-label="Loading the snapshots" className="lx-skeleton h-16 rounded-[16px]" />;
  if (list.length === 0) return <p className="rounded-[16px] border-2 border-dashed border-brand-400/30 px-4 py-6 text-center text-[13px] text-text-2">No snapshots yet.</p>;
  const when = new Intl.DateTimeFormat("en", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
  return (
    <Rows>
      {list.map((item) => (
        <li key={item.name} className="flex items-center gap-2 px-4 py-3">
          <div className="min-w-0 flex-1">
            <p title={item.name} className="truncate text-[13px] font-medium">
              {item.name}
            </p>
            <p className="mt-0.5 text-[12px] leading-snug text-text-2 tabular-nums">
              {when.format(new Date(item.created_at))} · {bytes(item.size_bytes)} · {item.memory ? "with open apps" : "disk only"}
            </p>
            {item.problem && <p className="mt-0.5 text-[12px] leading-snug break-words text-warning">{plain(item.problem)}</p>}
          </div>
          <Button size="sm" variant="secondary" disabled={busy || Boolean(item.problem)} onClick={() => onAsk({ step: "load", name: item.name })}>
            Load
          </Button>
          <Button size="icon-sm" variant="ghost" aria-label={`Delete ${item.name}`} title="Delete" disabled={busy} onClick={() => onAsk({ step: "delete", name: item.name })}>
            <Trash2 />
          </Button>
        </li>
      ))}
    </Rows>
  );
}
