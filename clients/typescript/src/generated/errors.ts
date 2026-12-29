// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

/** Details of an error. */
export interface ErrorData {
  detail?: string | null;
  kind: ErrorKind;
  retryable: boolean;
}

/** Stable name of an error; clients branch on it, never on `message`. */
export type ErrorKind =
  /** The message is not valid JSON. */
  | "parse_error"
  /** Valid JSON, but not a valid request envelope, or the first request is not `session.hello`. */
  | "invalid_request"
  /** No such method in this service (see `session.hello`). */
  | "method_not_found"
  /** The params do not match the method schema or break a rule outside it (name, labels, config). */
  | "invalid_params"
  /** A bug in `luzd`; its log has the details. */
  | "internal_error"
  /** The device's state does not allow the method (`devices.update` of a running device's config). */
  | "vm_state"
  /** The host or the image lacks what the method needs. */
  | "not_supported"
  /** Another operation holds the device or the image; retry later. */
  | "busy"
  /** No such device or image. */
  | "not_found"
  /** Passed through from a device's LVMP: its agent is not connected. */
  | "guest_unavailable"
  /** The operation did not finish in time. */
  | "timeout"
  /** The host lacks disk space, memory or handles. */
  | "resource"
  /** Versions do not match (API version, image and runtime). */
  | "incompatible"
  /** The name is taken, or the image is used by devices. */
  | "conflict"
  /** The device was created by another client: repeat with `force`. */
  | "force_required"
  /**
   * 1.8: a download failed — the network, the source's answer, a digest or signature that does not match
   * (`detail` names the address; ADR 0028).
   */
  | "download"
  /** 1.8: the operation was cancelled (`pull.cancel`; 1.9: `images.prepare_cancel`, `layers.build_cancel`). */
  | "cancelled"
  /** 1.9: not for a client over the network, or not with its token (`detail` names the method; ADR 0031, ADR 0044). */
  | "not_permitted";

/** The `error` member of a failed response. */
export interface ErrorObject {
  code: number;
  data: ErrorData;
  /** Human-readable, English; may change between versions. */
  message: string;
}

/** JSON-RPC request id, unique among the pending requests of one connection. */
export type Id = number | string;

/**
 * Correlation id of one operation across the engine, `luzvm` and their logs.
 * A retry of the same operation reuses it, and the server answers it only once.
 */
export type RequestId = string;
