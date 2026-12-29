// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands of the diagnostic file (`src-tauri/src/commands/diagnose.rs`). */

import { invoke } from "@tauri-apps/api/core";
import type { DiagnosisOptions } from "./diagnosis";

export interface Diagnosis {
  path: string;
  size_bytes: number;
  files: { name: string; size_bytes: number }[];
  left_out: { name: string; reason: string }[];
}

export const diagnosisIpc = {
  make: (id: string, options: DiagnosisOptions) => invoke<Diagnosis>("diagnose_device", { id, ...options }),
  show: (path: string) => invoke<void>("show_diagnosis", { path }),
};
