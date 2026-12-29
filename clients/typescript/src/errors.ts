// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

import type { ErrorData, ErrorKind, ErrorObject } from "./generated/index.js";

/**
 * A kind the service names (`not_found`, `force_required`, …), or one of this side: `transport`, `timeout` and, for a
 * connection over the network, `unauthorized` (the token), `forbidden` (the page or the host name) and `untrusted`
 * (the certificate).
 */
export type ApiErrorKind = ErrorKind | "transport" | "timeout" | "unauthorized" | "forbidden" | "untrusted";

/** A failed call. Branch on `kind`, never on `message`. */
export class ApiError extends Error {
  override readonly name = "ApiError";
  readonly kind: ApiErrorKind;
  /** The JSON-RPC code of the service's error; absent for errors of this side. */
  readonly code: number | undefined;
  /** Whether the same call may succeed later; repeat it with the same `requestId` to have it done once. */
  readonly retryable: boolean;
  /** The service's `data`, with `detail` when it has one. */
  readonly data: ErrorData | undefined;

  constructor(kind: ApiErrorKind, message: string, options: { code?: number; retryable?: boolean;
    data?: ErrorData; cause?: unknown } = {}) {
    super(message, { cause: options.cause });
    this.kind = kind;
    this.code = options.code;
    this.retryable = options.retryable ?? (kind === "transport" || kind === "timeout");
    this.data = options.data;
  }

  get detail(): string | undefined {
    return this.data?.detail ?? undefined;
  }

  /** The error of a response's `error` member. */
  static from(error: Partial<ErrorObject>): ApiError {
    const data = error.data;
    return new ApiError(data?.kind ?? "internal_error", error.message ?? "error", {
      retryable: data?.retryable ?? false,
      ...(error.code === undefined ? {} : { code: error.code }),
      ...(data === undefined ? {} : { data }),
    });
  }
}
