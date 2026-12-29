// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage, type Device } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { useToast } from "@/shared/ui/toaster";
import { proxiesIpc, type Proxy } from "./proxies-ipc";
import { useProxies } from "./proxies-provider";
import { namesOf, titleOf } from "./proxy-view";

interface DeleteProps {
  proxy: Proxy | null;
  users: readonly Device[];
  onClose: () => void;
  onDeleted: () => void;
  /** To give its devices another way out. */
  onUse: (id: string) => void;
}

/** Deletes a proxy: says which devices lose it. One that is on keeps it. */
export function DeleteProxyDialog({ proxy, users, onClose, onDeleted, onUse }: DeleteProps) {
  const { reload } = useProxies();
  const toast = useToast();
  const [error, setError] = React.useState<string | null>(null);
  const id = proxy?.id;
  React.useEffect(() => setError(null), [id]);
  const on = users.filter((device) => device.status.state !== "stopped");

  const remove = async () => {
    if (!proxy) return;
    try {
      await proxiesIpc.remove(proxy.id, users.length > 0);
      toast(`${titleOf(proxy)} deleted`);
      onClose();
      onDeleted();
    } catch (cause) {
      setError(errorMessage(cause));
    }
    await reload();
  };

  return (
    <Dialog
      open={proxy !== null}
      onOpenChange={(open) => !open && onClose()}
      title={proxy ? `Delete ${titleOf(proxy)}?` : ""}
      className="w-[min(480px,92vw)]"
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          {proxy && on.length > 0 ? (
            <Button onClick={() => onUse(proxy.id)}>Show its devices</Button>
          ) : (
            <Button variant="destructive" onClick={() => void remove()}>
              Delete proxy
            </Button>
          )}
        </>
      }
    >
      <p className="text-[13px] leading-relaxed text-text-2">
        {on.length > 0
          ? `${namesOf(on)} ${on.length === 1 ? "is on and uses" : "are on and use"} it. Turn ${on.length === 1 ? "it" : "them"} off or give ${on.length === 1 ? "it" : "them"} another proxy first.`
          : users.length > 0
            ? `${namesOf(users)} ${users.length === 1 ? "uses" : "use"} it. From the next start ${users.length === 1 ? "it connects" : "they connect"} directly, with the address of this computer.`
            : "No device uses it. Its address and password are taken out of the list."}
      </p>
    </Dialog>
  );
}
