// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { SwitchRow } from "@/shared/ui/switch";
import { Switches } from "./group";
import { member, withRecovery, type Config } from "./draft";

interface Props {
  config: Config;
  change: (change: (config: Config) => Config) => void;
}

/** What the service does when the device fails (ADR 0046). */
export function RecoveryFields({ config, change }: Props) {
  const row = (name: "after_failure" | "when_frozen", standard: boolean, title: string, text: string) => (
    <SwitchRow
      label={title}
      hint={text}
      checked={(member(config, `recovery.${name}`) as boolean | undefined) ?? standard}
      onChange={(on) => change((current) => withRecovery(current, name, on))}
    />
  );
  return (
    <Switches>
      {row("after_failure", true, "Start again after a failure", "When the virtual machine crashes or the graphics card is reset. At most 3 times in 30 minutes.")}
      {row("when_frozen", false, "Restart when it stops answering", "Ends a device that answers nothing for a minute. For work that runs alone: a wrong guess loses what was not saved.")}
    </Switches>
  );
}
