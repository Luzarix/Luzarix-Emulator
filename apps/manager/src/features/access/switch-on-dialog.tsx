// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { LockKeyhole } from "lucide-react";
import { errorMessage } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { ChoiceCards, type CardOption } from "@/shared/ui/choice-cards";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Select, TextArea } from "@/shared/ui/field";
import { PORT, addressLine, addressOf, choiceFor, isOn, reachOf, type Reach } from "./access";
import { accessApi, type NetworkAccess } from "./access-ipc";

/** Where to listen and which web pages may connect. A refusal of the service stays in the dialog. */
export function SwitchOnDialog({ network, onClose, onDone }: { network: NetworkAccess; onClose: () => void; onDone: () => void }) {
  const [reach, setReach] = React.useState<Reach>(network.listening ? reachOf(network) : addressOf(network) ? "network" : "computer");
  const [address, setAddress] = React.useState(addressOf(network));
  const [origins, setOrigins] = React.useState(network.origins.join("\n"));
  const [streamHosts, setStreamHosts] = React.useState((network.stream_hosts ?? []).join("\n"));
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState("");
  const addresses = network.computer_addresses ?? [];
  const choice = choiceFor(reach, address, network, origins, streamHosts);
  // The same dialog changes an access that is on.
  const on = isOn(network);

  const apply = async () => {
    if (!choice) return;
    setBusy(true);
    setError("");
    try {
      await accessApi.setNetwork(choice);
      onDone();
    } catch (cause) {
      setError(errorMessage(cause));
      setBusy(false);
    }
  };

  const reaches: CardOption<Reach>[] = [
    { value: "computer", title: "Only this computer", text: `127.0.0.1, port ${PORT}` },
    { value: "network", title: "My network", text: address ? `${address}, port ${PORT}` : "This computer is not connected to a network", disabled: !address },
  ];

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title="Access from other computers"
      className="w-[min(620px,94vw)]"
      description="Programs and web pages with a token use the emulator over a network connection."
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={apply} disabled={busy || !choice}>
            {busy ? (on ? "Saving…" : "Switching on…") : on ? "Save" : "Switch on"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <ChoiceCards label="Who can reach it" value={reach} options={reaches} onChange={setReach} className="grid-cols-2" />
        {reach === "network" && addresses.length > 1 && (
          <Field label="Address of this computer" hint="This computer is in several networks. The others must be in the one you choose.">
            <Select value={address} onChange={(event) => setAddress(event.target.value)}>
              {addresses.map((own) => (
                <option key={own.address} value={own.address}>
                  {addressLine(own)}
                </option>
              ))}
            </Select>
          </Field>
        )}
        <Field label="Web pages that may connect" hint="One per line, for example https://panel.example. Programs need none.">
          <TextArea className="font-mono text-[13px]" value={origins} onChange={(event) => setOrigins(event.target.value)} />
        </Field>
        <Field
          label="Screens may be streamed to"
          hint="Server names or addresses, one per line, for View and Control tokens. Each may always stream to its own computer."
        >
          <TextArea className="font-mono text-[13px]" value={streamHosts} onChange={(event) => setStreamHosts(event.target.value)} />
        </Field>
        <p className="flex items-center gap-2 text-[12px] text-text-2">
          <LockKeyhole className="size-3.5 shrink-0 text-success" /> Connections are always encrypted (TLS).
        </p>
        {network.listening && network.tls && !network.certificate_file && (
          <p className="text-[12px] text-warning">The certificate of your own set in settings.json is replaced by the service's one.</p>
        )}
      </div>
    </Dialog>
  );
}
