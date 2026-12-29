// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The TypeScript client of the Luzarix Emulator service API `lea/1` (`docs/api.md`).

export { Client, type ConnectOptions, type NetworkOptions, type SessionOptions } from "./client.js";
export type { NodeCertificate } from "./network/certificate.js";
export {
  CALL_TIMEOUT_MS,
  type AnyEventListener,
  type CallArgs,
  type CallOptions,
  type EventListener,
} from "./connection.js";
export type { PullOptions } from "./downloads.js";
export { defaultEndpoint } from "./endpoint.js";
export { ApiError, type ApiErrorKind } from "./errors.js";
export * from "./generated/index.js";
export { MESSAGE_LIMIT, type Transport } from "./transport.js";
