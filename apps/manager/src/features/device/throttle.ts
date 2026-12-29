// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

/** Calls `send` at most once per `period` ms; the last value given is always sent. */
export function throttled<T>(send: (value: T) => void, period: number): (value: T) => void {
  let last = -period;
  let waiting: { value: T } | null = null;
  return (value: T) => {
    const due = last + period - Date.now();
    if (!waiting && (last < 0 || due <= 0)) {
      last = Date.now();
      send(value);
      return;
    }
    const scheduled = waiting !== null;
    waiting = { value };
    if (scheduled) return;
    setTimeout(() => {
      const latest = waiting;
      waiting = null;
      last = Date.now();
      if (latest) send(latest.value);
    }, Math.max(due, 0));
  };
}
