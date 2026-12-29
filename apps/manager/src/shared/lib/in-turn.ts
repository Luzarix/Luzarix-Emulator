// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Reading something again and again whose answers must not overtake each other. */

export interface InTurn {
  /** Reads; a call during a reading makes one more follow it. Resolves when the last of them is done. */
  run: () => Promise<void>;
  /** What a reading in progress asks for has changed: one more follows it. Without one nothing happens. */
  outdated: () => void;
}

/** One reading at a time, so the last answer is never older than the last call. */
export function inTurn(read: () => Promise<void>): InTurn {
  let running: Promise<void> | null = null;
  let again = false;
  const readings = async () => {
    try {
      do {
        again = false;
        await read();
      } while (again);
    } finally {
      running = null;
    }
  };
  return {
    run: () => {
      again = true;
      return (running ??= readings());
    },
    outdated: () => {
      again = true;
    },
  };
}
