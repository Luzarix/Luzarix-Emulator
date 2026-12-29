// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { FolderOpen, Network, Plus, Trash2 } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { errorMessage } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Panel, Rows } from "@/shared/ui/panel";
import { useToast } from "@/shared/ui/toaster";
import { connected, isOn, reachOf, rightsLine, tokenUse } from "./access";
import { accessApi, type AccessList, type NetworkAccess, type TokenInfo } from "./access-ipc";
import { ConfirmDialog, type Question } from "./confirm-dialog";
import { CopyRow } from "./copy-row";
import { SwitchOnDialog } from "./switch-on-dialog";
import { TokenDialog } from "./token-dialog";
import type { NamedDevice } from "./token-rights";

/** How often the list is read again while the page is open: who is connected changes by itself. */
const REFRESH_MS = 3_000;

function useAccess() {
  const [list, setList] = React.useState<AccessList | null>(null);
  const refresh = React.useCallback(async () => {
    try {
      setList(await accessApi.list());
    } catch {
      // The service is away: the page's other parts say so. The next round tries again.
    }
  }, []);
  React.useEffect(() => {
    void refresh();
    const timer = setInterval(() => void refresh(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [refresh]);
  return { list, refresh };
}

/** Settings: the service's network access (off until switched on here) and its tokens. */
export function AccessSection({ devices }: { devices: NamedDevice[] }) {
  const { list, refresh } = useAccess();
  const toast = useToast();
  const [dialog, setDialog] = React.useState<"switch-on" | "token" | null>(null);
  const [question, setQuestion] = React.useState<Question | null>(null);
  if (!list) return null;
  const { network, tokens } = list;
  const on = isOn(network);
  const names = new Map(devices.map((device) => [device.id, device.name]));

  const attempt = async (work: () => Promise<unknown>) => {
    try {
      await work();
    } catch (cause) {
      toast(errorMessage(cause), "error");
    }
    await refresh();
  };

  const switchOff = () => {
    const off = () => attempt(() => accessApi.setNetwork({}));
    const count = connected(tokens);
    if (count === 0) return void off();
    const who = count === 1 ? "A program is connected" : `${count} connections are open`;
    setQuestion({ title: "Switch off access?", text: `${who}. Switching off ends it.`, action: "Switch off", run: off });
  };

  const remove = (name: string) =>
    setQuestion({
      title: `Remove the token "${name}"?`,
      text: "The program that uses it cannot connect any more, and its connections end at once.",
      action: "Remove",
      run: () => attempt(() => accessApi.removeToken(name)),
    });

  return (
    <Panel
      icon={<Network />}
      hue={network.listening ? "success" : "violet"}
      title="Access from other computers"
      description="Your own programs and web pages can use the emulator over the network. Each one needs a token, which says what it may do and with which devices."
      className="animate-rise"
      action={
        <div className="flex gap-2">
          <Button size="sm" variant="secondary" onClick={() => setDialog("switch-on")}>
            {on ? "Change…" : "Switch on…"}
          </Button>
          {on && (
            <Button size="sm" variant="destructive" onClick={switchOff}>
              Switch off
            </Button>
          )}
        </div>
      }
    >
      {network.problem && <Alert tone="warning">Access is not working: {plain(network.problem)}</Alert>}
      {network.listening && <Reached network={network} onShow={() => attempt(accessApi.showCertificate)} />}
      {on && <Tokens tokens={tokens} names={names} onAdd={() => setDialog("token")} onRemove={remove} />}
      {dialog === "switch-on" && (
        <SwitchOnDialog
          network={network}
          onClose={() => setDialog(null)}
          onDone={() => {
            setDialog(null);
            void refresh();
          }}
        />
      )}
      {dialog === "token" && <TokenDialog devices={devices} onClose={() => setDialog(null)} onDone={() => void refresh()} />}
      {question && <ConfirmDialog question={question} onClose={() => setQuestion(null)} />}
    </Panel>
  );
}

/** Where the emulator can be reached, and what a program checks to know it is the right one. */
function Reached({ network, onShow }: { network: NetworkAccess; onShow: () => void }) {
  if (!network.listening) return null;
  return (
    <div className="flex flex-col gap-4">
      <CopyRow label={reachOf(network) === "computer" ? "Address (this computer only)" : "Address"} value={network.listening} />
      {network.certificate_sha256 && (
        <CopyRow label="SHA-256 of the certificate" value={network.certificate_sha256}>
          {network.certificate_file && (
            <Button size="sm" variant="ghost" onClick={onShow}>
              <FolderOpen /> Show certificate file
            </Button>
          )}
        </CopyRow>
      )}
      {reachOf(network) === "network" && (
        <p className="text-[12px] leading-snug text-text-3">
          Windows Firewall must allow incoming connections on this port on your private network. Do not forward it from the internet; use a VPN for that.
        </p>
      )}
    </div>
  );
}

interface TokensProps {
  tokens: TokenInfo[];
  names: Map<string, string>;
  onAdd: () => void;
  onRemove: (name: string) => void;
}

function Tokens({ tokens, names, onAdd, onRemove }: TokensProps) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-3">
        <h3 className="text-[13px] font-medium">Tokens</h3>
        <Button size="sm" variant="secondary" onClick={onAdd}>
          <Plus /> Add token…
        </Button>
      </div>
      {tokens.length === 0 ? (
        <p className="rounded-[16px] border border-white/[0.1] bg-ink/35 px-4 py-3.5 text-[13px] text-text-2">No token yet: nobody can connect.</p>
      ) : (
        <Rows>
          {tokens.map((token) => (
            <li key={token.name} className="flex items-center gap-4 px-4 py-3 text-[13px]">
              <span className="min-w-0 flex-1">
                <span className="font-medium break-all">{token.name}</span>
                <span className={cn("mt-0.5 block text-[12px] leading-snug break-words", token.rights ? "text-text-2" : "text-warning")}>{rightsLine(token, names)}</span>
                <span className="mt-0.5 block text-[12px] text-text-3">{tokenUse(token, Date.now())}</span>
              </span>
              <Button size="sm" variant="ghost" aria-label={`Remove ${token.name}`} className="-mr-2" onClick={() => onRemove(token.name)}>
                <Trash2 /> Remove
              </Button>
            </li>
          ))}
        </Rows>
      )}
    </div>
  );
}
