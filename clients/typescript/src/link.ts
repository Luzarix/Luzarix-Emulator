// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// What carries the messages of a session, whatever it is made of. No Node modules: the browser entry uses it.

import type { ApiError } from "./errors.js";

/** One connection to the service, whatever carries it. */
export interface Transport {
  /** Sends one message (JSON text without a line end); throws `ApiError` when it cannot. */
  send(message: string): void;
  /** Sets the receiver of the messages; those that came before it are delivered first. */
  onMessage(listener: (message: string) => void): void;
  /** Sets what runs once when the connection ends, from either side; `reason` says why, when that is known. */
  onClose(listener: (reason?: ApiError) => void): void;
  close(): void;
}

/** The longest message of `lea/1`, the line end included. */
export const MESSAGE_LIMIT = 4 * 1024 * 1024;
