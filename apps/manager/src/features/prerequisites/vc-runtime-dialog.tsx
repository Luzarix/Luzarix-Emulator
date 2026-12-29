// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Download } from "lucide-react";
import { api, errorMessage, type VcRuntime } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { useToast } from "@/shared/ui/toaster";

/** Asked once per start of the manager when Microsoft's Visual C++ runtime is missing or too old (ADR 0026): what
 *  would run, and the user's consent to run it. */
export function VcRuntimeDialog({ onInstalled }: { onInstalled: () => void }) {
  const toast = useToast();
  const [runtime, setRuntime] = React.useState<VcRuntime | null>(null);
  const [installing, setInstalling] = React.useState(false);
  const [note, setNote] = React.useState<{ text: string; error: boolean } | null>(null);
  // Set when there is nothing left to install in this run: Windows has to restart first.
  const [done, setDone] = React.useState(false);

  React.useEffect(() => {
    api
      .prerequisites()
      .then((report) => setRuntime(report.vc_runtime.ready ? null : report.vc_runtime))
      .catch((cause) => toast(errorMessage(cause), "error"));
  }, [toast]);

  const close = () => {
    if (!installing) setRuntime(null);
  };

  const install = async () => {
    setInstalling(true);
    setNote(null);
    try {
      const report = await api.installVcRuntime();
      if (report.ready) {
        toast(report.message);
        setRuntime(null);
        onInstalled();
      } else {
        setNote({ text: plain(report.message), error: report.result === "installed" });
        setDone(report.result === "restart_needed");
      }
    } catch (cause) {
      setNote({ text: errorMessage(cause), error: true });
    } finally {
      setInstalling(false);
    }
  };

  return (
    <Dialog
      open={runtime !== null}
      onOpenChange={(open) => !open && close()}
      title="Microsoft Visual C++ runtime needed"
      description="The emulator cannot run without it. It is Microsoft's own component and is installed by Microsoft's installer; Windows asks for administrator permission."
      notice={note && <Alert tone={note.error ? "danger" : "info"}>{note.text}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={close} disabled={installing}>
            {done ? "Close" : "Not now"}
          </Button>
          {!done && (
            <Button onClick={() => void install()} disabled={installing}>
              <Download /> {installing ? "Installing…" : "Install"}
            </Button>
          )}
        </>
      }
    >
      {runtime && (
        <div className="flex flex-col gap-3 text-[13px]">
          <p className="text-text-2 first-letter:uppercase">{plain(runtime.message)}</p>
          <dl className="flex flex-col gap-3 rounded-[16px] border border-white/[0.1] bg-ink/35 px-4 py-3.5">
            <div>
              <dt className="text-[12px] text-text-2">Downloads</dt>
              <dd className="mt-0.5 font-mono text-[12px] leading-snug break-all select-text">{runtime.download_url}</dd>
            </div>
            <div>
              <dt className="text-[12px] text-text-2">Runs</dt>
              <dd className="mt-0.5 font-mono text-[12px] leading-snug break-all select-text">{runtime.command}</dd>
            </div>
          </dl>
        </div>
      )}
    </Dialog>
  );
}
