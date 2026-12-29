// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { FolderOpen } from "lucide-react";
import { bytes } from "@/shared/lib/format";
import { plain } from "@/shared/lib/words";
import { errorMessage } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { SwitchRow } from "@/shared/ui/switch";
import { Working } from "@/shared/ui/working";
import { asked, busyText, TRACE_SECONDS } from "./diagnosis";
import { diagnosisIpc, type Diagnosis } from "./diagnosis-ipc";

export interface DiagnosisTarget {
  id: string;
  name: string;
  running: boolean;
}

/** Makes the diagnostic file of one device; mounted while open. */
export function DiagnosisDialog({ device, onClose }: { device: DiagnosisTarget; onClose: () => void }) {
  const [options, setOptions] = React.useState({ trace: false, memory: false });
  const [busy, setBusy] = React.useState(false);
  const [made, setMade] = React.useState<Diagnosis | null>(null);
  const [error, setError] = React.useState("");
  const wanted = asked(options, device.running);

  const make = async () => {
    setBusy(true);
    setError("");
    try {
      setMade(await diagnosisIpc.make(device.id, wanted));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      // While it is made, the answer must not be lost.
      onOpenChange={(open) => !open && !busy && onClose()}
      title={`${device.name} — diagnostic file`}
      description="One file with the logs, settings and versions, for a report. Nothing is sent anywhere."
      className="w-[min(500px,94vw)]"
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        made ? (
          <>
            <Button variant="ghost" onClick={onClose}>
              Close
            </Button>
            <Button onClick={() => diagnosisIpc.show(made.path).catch((cause) => setError(errorMessage(cause)))}>
              <FolderOpen /> Show in folder
            </Button>
          </>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose} disabled={busy}>
              Cancel
            </Button>
            <Button onClick={make} disabled={busy}>
              Make the file
            </Button>
          </>
        )
      }
    >
      <div className="flex flex-col gap-4">
        {made ? (
          <Made made={made} />
        ) : (
          <>
            <p className="text-[13px] leading-relaxed text-text-2">
              Passwords, proxy addresses, tokens, the phone number and your user name are hidden. Android&apos;s log can hold other things apps wrote: look
              before you publish it.
            </p>
            <div className="flex flex-col gap-4 rounded-[16px] border border-white/[0.1] bg-ink/35 px-4 py-4">
              <SwitchRow
                label={`Record Android for ${TRACE_SECONDS} seconds`}
                hint={device.running ? "Which app drew, waited or was busy. Names the programs that ran." : "Only while the device runs."}
                checked={wanted.trace}
                disabled={!device.running || busy}
                onChange={(trace) => setOptions({ ...options, trace })}
              />
              <SwitchRow
                label="With the memory of a crash"
                hint="The memory of the crashed process: it can hold anything the device had open. Switch it on only when you are asked to."
                checked={wanted.memory}
                disabled={busy}
                onChange={(memory) => setOptions({ ...options, memory })}
              />
            </div>
          </>
        )}
        {busy && <Working>{busyText(wanted)}</Working>}
      </div>
    </Dialog>
  );
}

function Made({ made }: { made: Diagnosis }) {
  return (
    <div className="flex flex-col gap-3 text-[13px]">
      <Alert tone="success">
        Made: <span className="font-medium">{bytes(made.size_bytes)}</span>, {made.files.length} {made.files.length === 1 ? "file" : "files"}.
      </Alert>
      <p className="font-mono text-[12px] leading-snug break-all text-text-2 select-text">{made.path}</p>
      {made.left_out.length > 0 && (
        <details>
          <summary className="min-h-8 cursor-pointer content-center rounded-[8px] text-text-2 hover:text-foreground focus-visible:shadow-glow focus-visible:outline-none">Left out ({made.left_out.length})</summary>
          <ul className="mt-2 flex flex-col gap-1.5 text-[12px] leading-snug text-text-2">
            {made.left_out.map((gap) => (
              <li key={gap.name} className="break-words">
                <span className="font-medium text-foreground">{gap.name}</span>: {plain(gap.reason)}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
