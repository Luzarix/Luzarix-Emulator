// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage, type Device } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input } from "@/shared/ui/field";
import { SwitchRow } from "@/shared/ui/switch";
import { useToast } from "@/shared/ui/toaster";
import { changeOf, fieldsOf, losesPassword, problemOf, type ProxyFields } from "./address";
import { KindField } from "./kind-field";
import { proxiesIpc, type Proxy } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { namesOf, titleOf } from "./proxy-view";

/** Changes a proxy for every device that uses it. */
export function EditDialog({ proxy, users, onClose }: { proxy: Proxy | null; users: readonly Device[]; onClose: () => void }) {
  // Keyed: what was typed goes with the dialog.
  return proxy && <Editor key={proxy.id} proxy={proxy} users={users} onClose={onClose} />;
}

type SetField = <K extends keyof ProxyFields>(key: K, value: ProxyFields[K]) => void;

function passwordHint(stored: Proxy, fields: ProxyFields): string | undefined {
  if (losesPassword(stored, fields)) return "Another host or user needs the password entered again.";
  return stored.problem && !fields.password ? "The stored password cannot be read here: enter it again." : undefined;
}

function Editor({ proxy, users, onClose }: { proxy: Proxy; users: readonly Device[]; onClose: () => void }) {
  const { reload, check } = useProxies();
  const toast = useToast();
  // As it was when the dialog opened: a check that ends meanwhile changes nothing here.
  const [stored] = React.useState(proxy);
  const [fields, setFields] = React.useState<ProxyFields>(() => fieldsOf(proxy));
  const [error, setError] = React.useState<string | null>(null);
  const [saving, setSaving] = React.useState(false);
  const set: SetField = (key, value) => (setError(null), setFields((current) => ({ ...current, [key]: value })));
  const change = changeOf(stored, fields);
  const on = users.filter((device) => device.status.state !== "stopped");

  const save = async () => {
    const problem = problemOf(fields);
    if (problem || !change) return setError(problem);
    setSaving(true);
    try {
      await proxiesIpc.update(change);
      await reload();
      if (change.url) check([stored.id]);
      toast("Proxy saved");
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`Edit ${titleOf(stored)}`}
      description={users.length > 0 ? `Used by ${namesOf(users)}.` : undefined}
      className="w-[min(560px,94vw)]"
      notice={error ? <Alert tone="danger">{error}</Alert> : change?.url && on.length > 0 && <Alert>{`${namesOf(on)} ${on.length === 1 ? "is" : "are"} on: the new address is used at once, and open connections are closed.`}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={!change || saving} onClick={() => void save()}>
            {saving ? "Saving…" : "Save"}
          </Button>
        </>
      }
    >
      <Form stored={stored} fields={fields} set={set} />
    </Dialog>
  );
}

function Form({ stored, fields, set }: { stored: Proxy; fields: ProxyFields; set: SetField }) {
  const hint = passwordHint(stored, fields);
  return (
    <div className="flex flex-col gap-4 pt-1">
      <Field label="Name">
        <Input value={fields.name} maxLength={64} placeholder={`${stored.host}:${stored.port}`} onChange={(event) => set("name", event.target.value)} />
      </Field>
      <KindField label="Kind" value={fields.kind} onChange={(kind) => set("kind", kind)} />
      <div className="grid grid-cols-[1fr_120px] gap-4">
        <Field label="Host">
          <Input value={fields.host} onChange={(event) => set("host", event.target.value)} />
        </Field>
        <Field label="Port">
          <Input value={fields.port} inputMode="numeric" maxLength={5} onChange={(event) => set("port", event.target.value)} />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-4">
        <Field label="User">
          <Input value={fields.user} placeholder="None" autoComplete="off" onChange={(event) => set("user", event.target.value)} />
        </Field>
        <Field label="Password" hint={hint}>
          <Input
            type="password"
            value={fields.password}
            placeholder={stored.has_password && !hint ? "Unchanged" : "None"}
            autoComplete="new-password"
            onChange={(event) => set("password", event.target.value)}
          />
        </Field>
      </div>
      <Field label="Rotation link" hint="Your provider’s link that changes the exit address.">
        <Input
          value={fields.link}
          disabled={fields.dropLink}
          placeholder={fields.dropLink ? "Is taken out" : stored.can_rotate ? "Unchanged" : "None"}
          className="disabled:opacity-50"
          onChange={(event) => set("link", event.target.value)}
        />
      </Field>
      {stored.can_rotate && <SwitchRow label="Take the rotation link out" checked={fields.dropLink} onChange={(drop) => (set("dropLink", drop), drop && set("link", ""))} />}
    </div>
  );
}
