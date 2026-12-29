// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What the stream button says, and why a stream can have no sound. No imports but types: `node --test` runs it. */

import type { StreamInfo } from "@/shared/lib/ipc";

const CODECS = { h264: "H.264", hevc: "HEVC", av1: "AV1" };

export const NO_SOUND = "The device has no sound: switch \"Sound\" on in its settings and start it again.";

/** The stream button's label: what runs and that a click stops it. */
export function streamLabel(stream: StreamInfo | null): string {
  if (!stream) return "Stream the screen · WHIP";
  if (stream.state === "connecting") return "Connecting the stream… · click to stop";
  const encoder = stream.hardware ? "hardware encoder" : "software encoder";
  const latency = stream.latency ? ` · ${Math.round(stream.latency.p50_us / 1000)} ms to the network` : "";
  const codec = stream.codec ? ` · ${CODECS[stream.codec]}` : "";
  const sound = stream.sound ? " · with sound" : stream.sound_error ? ` · no sound: ${stream.sound_error}` : "";
  return `Streaming, ${stream.frames.toLocaleString("en-US")} frames${latency}${codec} · ${encoder}${sound} · click to stop`;
}
