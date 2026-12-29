// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input } from "@/shared/ui/field";
import { TOKEN_NAME, tokenRequest } from "./access";
import { accessApi, type Rights } from "./access-ipc";
import { CopyRow } from "./copy-row";
import { TokenRights, type NamedDevice } from "./token-rights";

/** Names a token, then shows it once. It lives in this dialog only and goes away when it closes. */
export function TokenDialog({ devices, onClose, onDone }: { devices: NamedDevice[]; onClose: () => void; onDone: () => void }) {
  const [name, setName] = React.useState("");
  const [token, setToken] = React.useState("");
  const [rights, setRights] = React.useState<Rights>("control");
  const [chosen, setChosen] = React.useState<string[]>([]);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState("");
  const valid = TOKEN_NAME.test(name);

  const add = async () => {
    if (!valid || busy) return;
    setBusy(true);
    setError("");
    try {
      setToken((await accessApi.addToken(tokenRequest(name, rights, chosen))).token);
      onDone();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      // A click beside the dialog must not lose a token that cannot be shown again.
      onOpenChange={(open) => !open && !token && onClose()}
      title={token ? `Token "${name}"` : "Add a token"}
      description={token ? undefined : "One for each program or computer, so that each can be removed on its own."}
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        token ? (
          <Button onClick={onClose}>Done</Button>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button onClick={add} disabled={!valid || busy}>
              Add
            </Button>
          </>
        )
      }
    >
      {token ? (
        <div className="flex flex-col gap-3">
          <CopyRow label="Token" value={token} />
          <Alert tone="warning">Copy it now: it will not be shown again. Keep it like a password.</Alert>
        </div>
      ) : (
        <div className="flex flex-col gap-5">
          <Field label="Name" hint="Latin letters, digits, dot, dash and underscore, for example laptop.">
            <Input value={name} autoFocus maxLength={64} onChange={(event) => setName(event.target.value)} onKeyDown={(event) => event.key === "Enter" && void add()} />
          </Field>
          <TokenRights devices={devices} rights={rights} chosen={chosen} onRights={setRights} onChosen={setChosen} />
        </div>
      )}
    </Dialog>
  );
}
