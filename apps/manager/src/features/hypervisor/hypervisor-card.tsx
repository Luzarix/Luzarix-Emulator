// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Cpu, RotateCw } from "lucide-react";
import { api, errorMessage } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Panel } from "@/shared/ui/panel";
import { problemText, type HypervisorProblem } from "../devices/readiness";

/** Kept while the manager runs, also when the page is left: the feature was switched on, and the user said "Later". */
const session = { switchedOn: false, later: false };

const TITLES: Record<HypervisorProblem, string> = {
  virtualization_off: "Switch on virtualization",
  hypervisor_feature: "Windows Hypervisor Platform is needed",
  hypervisor_idle: "Restart Windows to finish",
};

/** Shown while the computer cannot run a device: what to switch on, and the restart that finishes it. */
export function HypervisorCard({ problem }: { problem: HypervisorProblem | null }) {
  const [switchedOn, setSwitchedOn] = React.useState(session.switchedOn);
  if (!problem) return null;
  const restarts = problem === "hypervisor_idle" || (problem === "hypervisor_feature" && switchedOn);
  const shown = restarts ? "hypervisor_idle" : problem;

  return (
    <Panel icon={<Cpu />} hue="warning" title={TITLES[shown]} className="mb-5 animate-rise gap-4 text-[13px] leading-relaxed">
      {shown === "virtualization_off" && <Firmware />}
      {shown === "hypervisor_feature" && <TurnOn onDone={() => setSwitchedOn((session.switchedOn = true))} />}
      {shown === "hypervisor_idle" && <Restart />}
    </Panel>
  );
}

function Firmware() {
  return (
    <>
      <p className="text-text-2">{problemText({ id: "virtualization_off", message: "" })} Devices cannot run without it.</p>
      <ol className="flex list-decimal flex-col gap-1.5 rounded-[16px] border border-white/[0.1] bg-ink/35 py-3.5 pr-4 pl-9 text-text-2 marker:text-brand-300">
        <li>Restart the computer and open the BIOS (UEFI) settings: usually Del or F2 right after power on.</li>
        <li>Switch on &quot;Intel Virtualization Technology (VT-x)&quot; or &quot;SVM Mode&quot; (AMD), often under Advanced or CPU.</li>
        <li>Save the settings and start Windows again.</li>
      </ol>
    </>
  );
}

function TurnOn({ onDone }: { onDone: () => void }) {
  const [working, setWorking] = React.useState(false);
  const [note, setNote] = React.useState<{ text: string; error: boolean } | null>(null);
  const turnOn = async () => {
    setWorking(true);
    setNote(null);
    try {
      const report = await api.turnOnHypervisor();
      if (report.result === "restart_needed") return onDone();
      if (report.result === "refused") setNote({ text: "Administrator permission was not given. Nothing was changed.", error: false });
      else setNote({ text: `Windows ended with code ${report.code}. Switch it on by hand: open "Windows Features", tick "Windows Hypervisor Platform", press OK and restart.`, error: true });
    } catch (cause) {
      setNote({ text: errorMessage(cause), error: true });
    } finally {
      setWorking(false);
    }
  };
  return (
    <>
      <p className="text-text-2">
        Devices run on &quot;Windows Hypervisor Platform&quot;, a part of Windows made by Microsoft. Switching it on needs the administrator&apos;s consent and a restart. Other programs that use virtualization keep working on current versions.
      </p>
      {note && <Alert tone={note.error ? "danger" : "info"}>{note.text}</Alert>}
      <div>
        <Button onClick={() => void turnOn()} disabled={working}>
          {working ? "Turning on…" : "Turn on"}
        </Button>
      </div>
    </>
  );
}

function Restart() {
  const [later, setLater] = React.useState(session.later);
  const [asking, setAsking] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const restart = () => {
    setAsking(false);
    setError(null);
    api.restartWindows().catch((cause) => setError(errorMessage(cause)));
  };
  return (
    <>
      <p className="text-text-2">
        {later ? "Devices can start after the next restart of Windows." : "Windows Hypervisor Platform starts to work after a restart of Windows."}
      </p>
      <p className="text-[12px] text-text-3">
        Still shown after a restart? In a terminal run as administrator: <span className="font-mono text-text-2 select-text">bcdedit /set hypervisorlaunchtype auto</span>, then restart again.
      </p>
      {error && <Alert tone="danger">{error}</Alert>}
      <div className="flex gap-2">
        <Button onClick={() => setAsking(true)}>
          <RotateCw /> Restart now
        </Button>
        {!later && (
          <Button variant="ghost" onClick={() => setLater((session.later = true))}>
            Later
          </Button>
        )}
      </div>
      <Dialog
        open={asking}
        onOpenChange={setAsking}
        title="Restart Windows now?"
        className="w-[min(460px,92vw)]"
        description="Save your work first: every program is closed."
        footer={
          <>
            <Button variant="ghost" onClick={() => setAsking(false)}>
              Cancel
            </Button>
            <Button onClick={restart}>Restart</Button>
          </>
        }
      >
        <p className="text-[13px] text-text-2">The computer restarts at once.</p>
      </Dialog>
    </>
  );
}
