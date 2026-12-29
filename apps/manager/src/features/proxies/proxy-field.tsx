// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { TriangleAlert } from "lucide-react";
import { errorMessage } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import { plain } from "@/shared/lib/words";
import { Button } from "@/shared/ui/button";
import { Input } from "@/shared/ui/field";
import { Working } from "@/shared/ui/working";
import { Group } from "../device-settings/group";
import { CheckResult } from "./check-result";
import { KindField } from "./kind-field";
import { needsKind, proxyLines } from "./lines";
import { proxiesIpc, type Proxy, type ProxyKind } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { ProxyPicker, type Way } from "./proxy-picker";
import { ago, failureOf } from "./proxy-view";

interface ProxyFieldProps {
  value: Way;
  onChange: (way: Way) => void;
  /** Under the field in place of the proxy's own line: the address of the device's own, and what can be done about it. */
  note?: React.ReactNode;
  /** An address is typed and not added yet: saving now would leave it out. */
  onUnfinished?: (unfinished: boolean) => void;
}

/** What a device connects through; a new proxy can be added right here, and is then chosen. */
export function ProxyField({ value, onChange, note, onUnfinished }: ProxyFieldProps) {
  const { list } = useProxies();
  const [adding, setAdding] = React.useState(false);
  const box = useInSight(`${adding} ${value.way === "listed" ? value.id : value.way}`);
  const under = adding ? (
    <AddHere onAdded={(id) => (setAdding(false), onChange({ way: "listed", id }))} onCancel={() => setAdding(false)} onUnfinished={onUnfinished} />
  ) : (
    (note ?? (value.way === "listed" && <ProxyNote id={value.id} />))
  );
  return (
    <>
      <Group label="Proxy">
        <ProxyPicker label="Proxy" value={value} list={list} onChange={(way) => (setAdding(false), onChange(way))} onAdd={() => setAdding(true)} />
      </Group>
      {/* The whole width, also where the field has a half of it (`Connection`). */}
      <div ref={box} className={cn("col-span-full -mt-2 scroll-mb-5", !under && "hidden")}>
        {under}
      </div>
    </>
  );
}

/** What opens under the field, or is said there after a choice, is scrolled into sight; not when the dialog opens. */
function useInSight(changed: string) {
  const box = React.useRef<HTMLDivElement>(null);
  const before = React.useRef(changed);
  React.useLayoutEffect(() => {
    if (before.current !== changed) box.current?.scrollIntoView({ block: "nearest" });
    before.current = changed;
  }, [changed]);
  return box;
}

interface AddHereProps extends Pick<ProxyFieldProps, "onUnfinished"> {
  onAdded: (id: string) => void;
  onCancel: () => void;
}

/** One line for a new proxy, in any of the usual forms. */
function AddHere({ onAdded, onCancel, onUnfinished }: AddHereProps) {
  const { reload, check } = useProxies();
  const [line, setLine] = React.useState("");
  const [kind, setKind] = React.useState<ProxyKind>("http");
  const [saving, setSaving] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const ready = proxyLines(line).length === 1 && !saving;
  const box = useInSight(`${needsKind(line)} ${error}`);
  const typed = line.trim() !== "";
  React.useEffect(() => {
    onUnfinished?.(typed);
    return () => onUnfinished?.(false);
  }, [typed, onUnfinished]);

  const add = async () => {
    if (!ready) return;
    setSaving(true);
    setError(null);
    try {
      const { added, skipped } = await proxiesIpc.importLines(line, kind);
      const id = added[0]?.id ?? skipped[0]?.listed;
      if (!id) return setError(skipped[0]?.reason ?? "This line names no proxy");
      await reload();
      check([id]);
      onAdded(id);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div ref={box} className="flex animate-fade-in scroll-mb-5 flex-col gap-3 rounded-[14px] border border-white/[0.1] bg-ink/35 p-3">
      <Input
        autoFocus
        aria-label="Address of the proxy"
        value={line}
        placeholder="host:port:user:password or socks5://user:password@host:port"
        onChange={(event) => (setLine(event.target.value), setError(null))}
        onKeyDown={(event) => event.key === "Enter" && void add()}
        className="font-mono text-[13px]"
      />
      {needsKind(line) && <KindField label="Its kind" value={kind} onChange={setKind} />}
      {error && <Warning>{plain(error)}</Warning>}
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" variant={typed ? "primary" : "secondary"} disabled={!ready} onClick={() => void add()}>
          {saving ? "Adding…" : "Add and check"}
        </Button>
      </div>
    </div>
  );
}

function Warning({ children, action }: { children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <p role="status" className="flex items-start gap-2 text-[12px] leading-[18px] text-warning">
      <TriangleAlert aria-hidden className="mt-0.5 size-3.5 shrink-0" />
      <span className="min-w-0 flex-1 break-words">
        {children} {action}
      </span>
    </p>
  );
}

function CheckLink({ proxy, children }: { proxy: Proxy; children: string }) {
  const { check } = useProxies();
  return (
    <button
      type="button"
      onClick={() => check([proxy.id])}
      className="-my-1 cursor-pointer rounded-[6px] py-1 font-medium text-brand-300 hover:text-brand-200 focus-visible:shadow-glow focus-visible:outline-none"
    >
      {children}
    </button>
  );
}

/** What the chosen proxy means for the device. */
function ProxyNote({ id }: { id: string }) {
  const { find, checks } = useProxies();
  const proxy = find(id);
  if (checks.checking.has(id)) return <Working className="text-[12px]">Checking it…</Working>;
  if (!proxy) return <Warning>The device does not start with a proxy that is not in the list.</Warning>;
  if (proxy.problem) return <Warning>{plain(proxy.problem)}</Warning>;
  const check = proxy.last_check;
  if (check && !check.ok) {
    return (
      <Warning action={<CheckLink proxy={proxy}>Check again</CheckLink>}>
        {plain(failureOf(check))} ({ago(check.checked_at_ms, Date.now())}). Until it works, the device has no internet.
      </Warning>
    );
  }
  if (!check) {
    return (
      <p className="text-[12px] leading-[18px] text-text-2">
        Whether it works is not known yet. <CheckLink proxy={proxy}>Check it now</CheckLink>
      </p>
    );
  }
  return (
    <div className="animate-fade-in rounded-[14px] border border-white/[0.1] bg-ink/35 px-4 py-3">
      <CheckResult check={check} named />
      <p className="mt-3 text-[12px] leading-[18px] text-text-3">
        Checked {ago(check.checked_at_ms, Date.now())}. <CheckLink proxy={proxy}>Check again</CheckLink>
      </p>
    </div>
  );
}
