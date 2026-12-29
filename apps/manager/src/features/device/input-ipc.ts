// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands of a device window's input (`src-tauri/src/commands/input.rs`). */

import { invoke } from "@tauri-apps/api/core";
import type { PadState } from "./gamepad";

export const inputIpc = {
  gamepad: (id: string, state: PadState) => invoke<void>("gamepad_state", { id, buttons: state.buttons, axes: state.axes }),
  inFront: () => invoke<boolean>("window_in_front"),
};
