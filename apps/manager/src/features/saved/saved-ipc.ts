// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { invoke } from "@tauri-apps/api/core";

export interface Snapshot {
  name: string;
  size_bytes: number;
  created_at: string;
  /** The running Android is in it; otherwise the disk alone, and the next start boots. */
  memory?: boolean;
  /** Why nothing can start from it; it can still be deleted. */
  problem?: string;
}

export const savedIpc = {
  /** Answers with the service's reason when this device cannot be saved while it runs. */
  suspend: (id: string) => invoke<string | null>("suspend_device", { id }),
  list: (id: string) => invoke<Snapshot[]>("list_snapshots", { id }),
  save: (id: string, name: string) => invoke<void>("save_snapshot", { id, name }),
  load: (id: string, name: string) => invoke<void>("load_snapshot", { id, name }),
  delete: (id: string, name: string) => invoke<void>("delete_snapshot", { id, name }),
};
