// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The commands and events of a device's display and sound (`src-tauri/src/commands/{panel,sound}.rs`). */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type SoundSource = "silence" | "microphone" | "file";

/** `audio.status` of LVMP. */
export interface SoundState {
  playing: boolean;
  recording: boolean;
  volume: number;
  muted: boolean;
  input: SoundSource;
  input_file?: string | null;
}

export type Rotated = "turned" | "kept" | "unsupported";

export const panel = {
  watch: (id: string) => invoke<void>("watch_device", { id }),
  rotate: (id: string) => invoke<Rotated>("rotate_device", { id }),
  soundOutput: (id: string, change: { volume?: number; muted?: boolean }) => invoke<SoundState>("sound_output", { id, ...change }),
  soundInput: (id: string, source: SoundSource, path?: string, repeat = false) => invoke<SoundState>("sound_input", { id, source, path, repeat }),
  pickWav: () => invoke<string | null>("pick_wav"),
  display: (handler: (event: { id: string; turns: number }) => void) =>
    listen<{ id: string; turns: number }>("device-display", (event) => handler(event.payload)),
  audio: (handler: (event: { id: string; state: SoundState | null; problem: string | null }) => void) =>
    listen<{ id: string; state: SoundState | null; problem: string | null }>("device-audio", (event) => handler(event.payload)),
};
