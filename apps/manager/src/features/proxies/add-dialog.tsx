// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Check, ListChecks, TriangleAlert } from "lucide-react";
import { errorMessage } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { cn } from "@/shared/lib/cn";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input, TextArea } from "@/shared/ui/field";
import { useToast } from "@/shared/ui/toaster";
import { isLink } from "./address";
import { CheckFirst } from "./check-first";
import { KindField } from "./kind-field";
import { importedText, outcomes, proxyLines, refusedLines, urlOfLine, type Outcome } from "./lines";
import { proxiesIpc, type ImportedProxies, type ProxyKind } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { titleOf } from "./proxy-view";

const EXAMPLE = "203.0.113.5:1080:user:password\nsocks5://user:password@proxy.example:1080\nhttp://198.51.100.7:8080";

interface Report extends ImportedProxies {
  text: string;
}

/** Adds one proxy or a whole list of a provider. Made anew at each opening: what was typed goes with it. */
export function AddDialog({ onClose, onAdded }: { onClose: () => void; onAdded: () => void }) {
  const add = useAdding(onClose, onAdded);
  const { lines, report } = add;
  const count = lines.length;
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={report ? importedText(report) : "Add proxies"}
      description={report ? undefined : "One in each line, in any of the usual forms."}
      className="w-[min(600px,94vw)]"
      notice={add.error && <Alert tone="danger">{add.error}</Alert>}
      footer={
        report ? (
          <>
            {report.skipped.some((item) => !item.listed) && (
              <Button variant="secondary" onClick={add.correct}>
                Correct the lines
              </Button>
            )}
            <Button onClick={onClose}>Done</Button>
          </>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button disabled={count === 0 || add.saving} onClick={() => void add.submit()}>
              {add.saving ? "Adding…" : count > 1 ? `Add ${count} proxies` : "Add proxy"}
            </Button>
          </>
        )
      }
    >
      {report ? <Outcomes items={outcomes(report.text, report)} /> : <Form add={add} />}
    </Dialog>
  );
}

function useAdding(onClose: () => void, onAdded: () => void) {
  const { reload, check } = useProxies();
  const toast = useToast();
  const [text, setText] = React.useState("");
  const [kind, setKind] = React.useState<ProxyKind>("http");
  const [name, setName] = React.useState("");
  const [link, setLink] = React.useState("");
  const [saving, setSaving] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [report, setReport] = React.useState<Report | null>(null);
  const lines = React.useMemo(() => proxyLines(text), [text]);
  const single = lines.length === 1;

  const submit = async () => {
    if (single && link.trim() && !isLink(link)) return setError("The rotation link begins with http:// or https://");
    setSaving(true);
    setError(null);
    try {
      const result = await proxiesIpc.importLines(text, kind);
      const [only] = result.added;
      if (single && only && (name.trim() || link.trim())) {
        await proxiesIpc.update({ proxy: only.id, name: name.trim() || undefined, rotate_url: link.trim() || undefined });
      }
      await reload();
      check(result.added.map((proxy) => proxy.id));
      if (result.added.length > 0) onAdded();
      if (result.skipped.length > 0) return setReport({ ...result, text });
      toast(importedText(result));
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setSaving(false);
    }
  };
  /** The refused lines alone, to be written anew. */
  const correct = () => {
    if (report) setText(refusedLines(report.text, report));
    setReport(null);
  };
  const url = single ? urlOfLine(lines[0].text, kind) : null;
  return { text, setText, kind, setKind, name, setName, link, setLink, lines, url, single, saving, error, report, submit, correct };
}

function Form({ add }: { add: ReturnType<typeof useAdding> }) {
  return (
    <div className="flex flex-col gap-4 pt-1">
      <Field label="Proxies" hint="host:port · host:port:user:password · user:password@host:port · socks5://user:password@host:port">
        <TextArea
          autoFocus
          wrap="off"
          value={add.text}
          placeholder={EXAMPLE}
          onChange={(event) => add.setText(event.target.value)}
          className="h-[142px] min-h-[94px] font-mono text-[13px] leading-6 [@media(max-height:680px)]:h-[94px]"
        />
      </Field>
      <KindField label="Kind, for the lines that do not name one" value={add.kind} onChange={add.setKind} />
      {add.lines.length < 2 && <CheckFirst url={add.url} />}
      {add.single && (
        <div className="grid animate-fade-in grid-cols-[1fr_1.9fr] gap-4">
          <Field label="Name" hint="Optional.">
            <Input value={add.name} maxLength={64} onChange={(event) => add.setName(event.target.value)} />
          </Field>
          <Field label="Rotation link" hint="Your provider’s link that changes the exit address. Optional.">
            <Input value={add.link} placeholder="https://" onChange={(event) => add.setLink(event.target.value)} />
          </Field>
        </div>
      )}
    </div>
  );
}

const LOOK = {
  added: { icon: Check, tone: "text-success" },
  listed: { icon: ListChecks, tone: "text-text-2" },
  refused: { icon: TriangleAlert, tone: "text-warning" },
};

/** What became of each line. */
function Outcomes({ items }: { items: Outcome[] }) {
  return (
    <ul className="divide-y divide-white/[0.07] rounded-[16px] border border-white/[0.1] bg-ink/35 text-[13px]">
      {items.map((item) => {
        const { icon: Icon, tone } = LOOK[item.result];
        return (
          <li key={item.line} className="flex min-h-10 items-center gap-3 px-3.5 py-2 [contain-intrinsic-size:auto_40px] [content-visibility:auto]">
            <Icon aria-hidden className={cn("size-4 shrink-0", tone)} />
            <span className="w-16 shrink-0 text-text-3 tabular-nums">Line {item.line}</span>
            <span className="min-w-0 flex-1 break-words">{item.result === "added" ? `${titleOf(item.proxy)} added` : capital(plain(item.reason))}</span>
          </li>
        );
      })}
    </ul>
  );
}

const capital = (text: string) => (text ? text[0].toUpperCase() + text.slice(1) : text);
