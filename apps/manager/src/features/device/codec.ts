// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The video formats a stream can be sent as (ADR 0048). No imports: `node --test` runs it. */

export type CodecChoice = "h264" | "auto" | "hevc" | "av1";
export type Codec = Exclude<CodecChoice, "auto">;

export const CODEC_NAMES: Record<Codec, string> = { h264: "H.264", hevc: "HEVC", av1: "AV1" };

/** The entries of "Video format". `encodable`: what `host.check` lists; `null` while not known, then nothing is disabled. */
export function codecChoices(encodable: readonly string[] | null): { value: CodecChoice; label: string; disabled: boolean }[] {
  const missing = (codec: Codec) => encodable !== null && !encodable.includes(codec);
  const found = encodable?.filter((codec): codec is Codec => codec in CODEC_NAMES).map((codec) => CODEC_NAMES[codec]);
  return [
    { value: "h264", label: "H.264 — plays everywhere", disabled: false },
    { value: "auto", label: found?.length ? `Automatic (${found.join(", ")})` : "Automatic", disabled: false },
    ...(["hevc", "av1"] as const).map((codec) => ({
      value: codec,
      label: missing(codec) ? `${CODEC_NAMES[codec]} — this computer cannot encode it` : CODEC_NAMES[codec],
      disabled: missing(codec),
    })),
  ];
}

/** The format the dialog starts with: the remembered one, if this computer can send it. */
export function usableCodec(codec: CodecChoice, encodable: readonly string[] | null): CodecChoice {
  return codecChoices(encodable).some((item) => item.value === codec && !item.disabled) ? codec : "h264";
}

export function codecHint(codec: CodecChoice): string {
  if (codec === "h264") return "Every player shows it.";
  const warning = "A viewer whose player cannot read the format sees nothing.";
  return codec === "auto" ? `The best one your server takes. ${warning}` : warning;
}
