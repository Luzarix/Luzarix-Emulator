// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { SwitchRow } from "@/shared/ui/switch";

/** "Root access" of both dialogs (ADR 0030). */

interface RootFieldProps {
  /** The image can switch root off. */
  supported: boolean;
  on: boolean;
  onChange: (on: boolean) => void;
}

export function RootField({ supported, on, onChange }: RootFieldProps) {
  return (
    <SwitchRow
      label="Root access"
      hint={supported ? "Off: adb root and su do nothing on this device. The device stays a developer build." : "This image cannot switch root off."}
      // Root already off on an image that cannot do it (written in the text): turning it on stays possible.
      disabled={!supported && on}
      checked={on}
      onChange={onChange}
    />
  );
}
