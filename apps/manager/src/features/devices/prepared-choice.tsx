// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { SwitchRow } from "@/shared/ui/switch";
import type { PreparedChoice } from "../images/prepare-state";

/** "Start from the prepared disk" of the create dialog (ADR 0029). */
export function PreparedChoiceField({ choice, checked, onChange }: { choice: PreparedChoice; checked: boolean; onChange: (on: boolean) => void }) {
  if (choice === "hidden") return null;
  const offered = choice === "offered";
  return (
    <SwitchRow
      label="Start from the prepared disk"
      hint={
        offered
          ? "Each device gets its own serial number, Wi-Fi name, SIM, battery and sensors. Other values Android generates at its first boot may be the same on devices made from one prepared disk."
          : "A device with Google services starts from the plain image."
      }
      disabled={!offered}
      checked={offered && checked}
      onChange={onChange}
    />
  );
}
