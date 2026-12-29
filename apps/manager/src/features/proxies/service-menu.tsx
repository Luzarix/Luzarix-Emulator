// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input } from "@/shared/ui/field";
import { Menu, MenuChoice, MenuChoices, MenuContent, MenuItem, MenuLabel, MenuSeparator, MenuTrigger } from "@/shared/ui/menu";
import { AUTOMATIC, CHECK_SERVICES, isOwnService, serviceName, serviceUrl } from "./check-service";
import { useProxies } from "./proxies-provider";

/** Which service tells the exit address: chosen by itself, one of the known ones, or the person's own. `children` opens
 *  the menu. */
export function ServiceMenu({ children, align = "end" }: { children: React.ReactNode; align?: "start" | "end" }) {
  const { service, chooseService } = useProxies();
  const [writing, setWriting] = React.useState(false);
  return (
    <>
      <Menu>
        <MenuTrigger asChild>{children}</MenuTrigger>
        <MenuContent align={align} className="w-[232px]">
          <MenuLabel>Check via: the service that tells the exit address</MenuLabel>
          <MenuChoices value={service} onValueChange={chooseService}>
            <MenuChoice value={AUTOMATIC}>{serviceName(AUTOMATIC)}</MenuChoice>
            {CHECK_SERVICES.map(({ name, url }) => (
              <MenuChoice key={url} value={url}>
                {name}
              </MenuChoice>
            ))}
            {isOwnService(service) && <MenuChoice value={service}>{serviceName(service)}</MenuChoice>}
          </MenuChoices>
          <MenuSeparator />
          <MenuItem onSelect={() => setWriting(true)}>Own address…</MenuItem>
        </MenuContent>
      </Menu>
      {writing && <OwnService kept={isOwnService(service) ? service : ""} onClose={() => setWriting(false)} onChoose={chooseService} />}
    </>
  );
}

function OwnService({ kept, onClose, onChoose }: { kept: string; onClose: () => void; onChoose: (service: string) => void }) {
  const [text, setText] = React.useState(kept);
  const url = serviceUrl(text);
  const use = () => {
    if (!url) return;
    onChoose(url);
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title="Your own check service"
      className="w-[min(440px,92vw)]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={!url} onClick={use}>
            Use it
          </Button>
        </>
      }
    >
      <Field className="pt-2" label="Address" hint="An https:// page that answers with the visitor’s IP address as plain text.">
        <Input autoFocus value={text} placeholder="https://ip.example.com/" onChange={(event) => setText(event.target.value)} onKeyDown={(event) => event.key === "Enter" && use()} />
      </Field>
    </Dialog>
  );
}
