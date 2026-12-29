// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** What this computer's graphics card decodes for a running device's apps (`vm.status` `video`, ADR 0041).
 *  No imports: `node --test` runs it. */

export interface DeviceVideo {
  /** Absent until the graphics card has been asked. */
  codecs?: string[];
  problem?: string;
}

const NAMES: Record<string, string> = { avc: "H.264", hevc: "HEVC", vp9: "VP9", av1: "AV1" };

/** The line under the switches, or nothing: the device is off, or Android decodes everything by itself. */
export function videoHint(video: DeviceVideo | null): string | undefined {
  if (!video) return undefined;
  const { codecs, problem } = video;
  const decoded = codecs?.length ? `The graphics card decodes ${codecs.map((codec) => NAMES[codec] ?? codec).join(", ")} video for this device.` : null;
  if (problem) return decoded ? `${decoded} Last problem: ${problem}` : `The graphics card decodes no video here: ${problem}`;
  if (decoded) return decoded;
  return codecs ? "The graphics card decodes none of the video formats; Android decodes them." : undefined;
}
