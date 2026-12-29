// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { DeviceSelector } from "./devices.js";
import type { VideoCodec } from "./host.js";

/** The codec `stream.start` asks for (1.9). */
export type CodecChoice =
  | "hevc" | "av1"
  /** Without a word: every player shows it. */
  | "h264"
  /** The offer lists AV1 and HEVC, where this computer encodes them in hardware, then H.264; the server's answer decides. */
  | "auto";

/** Why a stream ended. */
export type EndReason =
  /** `stream.stop`. */
  | "stopped"
  /** The connection that started it closed. */
  | "client_gone"
  /** The device stopped (its frame ring closed). */
  | "device_stopped"
  /** The WHIP server refused the offer or the WebRTC session failed. */
  | "server"
  /** The encoder or the frame source failed. */
  | "error";

/** Params of `stream.start`. */
export interface StartParams {
  /** Video bitrate, kbit/s; default 4000. */
  bitrate_kbps?: number | null;
  /**
   * The codec of the picture (1.9), H.264 when left out. A named one is the only one offered: a server that refuses it ends the stream with
   * `server`. `not_supported` when it is HEVC or AV1 and no hardware encoder for it runs here (`host.check` `encoders`).
   */
  codec?: CodecChoice;
  device: DeviceSelector;
  /** Frames per second at most; default 30. */
  fps?: number | null;
  /** What the device plays too, as a second track (1.9). `not_supported` when the device gives no sound. */
  sound?: boolean;
  /** Bearer token of the WHIP endpoint; never returned or logged. */
  token?: string | null;
  /**
   * The WHIP endpoint the offer is posted to (`http://…` or `https://…`). With a token below `manage` (1.9) its host is
   * the client's own address or one of `network.stream_hosts`.
   */
  url: string;
}

/** A stream (`stream.start`, `stream.list`, event `stream.state`). */
export interface StreamInfo {
  bitrate_kbps: number;
  /** The codec that is sent (1.9), known once the server has answered. */
  codec?: VideoCodec | null;
  /** The device's id. */
  device: string;
  /** The encoder's name, once it runs. */
  encoder?: string | null;
  /** What failed, for people (with `server` and `error`). */
  error?: string | null;
  fps: number;
  /** Frames sent so far. */
  frames: number;
  /** Whether the encoder is a hardware one. */
  hardware?: boolean | null;
  id: string;
  /** How long the last frames took to leave (1.7); known once frames are sent. */
  latency?: StreamLatency | null;
  /** With `ended`. */
  reason?: EndReason | null;
  /**
   * Whether the stream carries what the device plays (1.9). It becomes `false` when the server refuses the sound; the
   * picture goes on.
   */
  sound?: boolean;
  /** Why there is no sound though it was asked for, for people (1.9). */
  sound_error?: string | null;
  /** Known with `encoder`. */
  source?: StreamSource | null;
  started_at_ms: number;
  state: StreamState;
  /** For a token below `manage` (1.9) without the path, which often is a secret of the media server. */
  url: string;
}

/**
 * From a frame's publication in the device's frame ring (its `time_us`) to the moment its encoded picture is
 * handed to WebRTC, over the last frames sent (1.7): the wait for the next frame slot at `fps`, the colour
 * conversion and the encoder. The network and the receiver's buffer come on top.
 */
export interface StreamLatency {
  /** How many of the last frames the figures cover (at most 64). */
  frames: number;
  /** Median, microseconds. */
  p50_us: number;
  /** 95th percentile, microseconds. */
  p95_us: number;
}

/** Result of `stream.list`. */
export interface StreamList {
  streams: StreamInfo[];
}

/** Where a stream's frames come from. */
export type StreamSource =
  /** The GPU device's shared textures: NV12 and the encoder on the GPU, no pixel through the CPU. */
  | "textures"
  /** Pixels of the frame ring (a device drawn by the processor): NV12 on the CPU. */
  | "pixels";

/** A stream's life: `connecting` → `live` → `ended`. */
export type StreamState =
  /** The offer is posted, the WebRTC session is being set up. */
  | "connecting"
  /** Frames are sent. */
  | "live"
  /** Over; `reason` says why. */
  | "ended";

/** Params of `stream.stop`. */
export interface StreamTarget {
  /** The stream's id from `stream.start`. */
  stream: string;
}
