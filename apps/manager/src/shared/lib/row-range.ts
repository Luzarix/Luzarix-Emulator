// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Which rows of a long list are drawn. No imports: `node --test` runs it as it is. */

/** Rows drawn beyond each edge: the next ones are there before they come into sight, and the Tab key finds them. */
const BEYOND = 6;

export interface RowRange {
  from: number;
  /** The first one not drawn. */
  to: number;
}

/** `passed`: pixels of the list above the upper edge of what is seen; less than 0 while something stands over it. */
export function rowsInSight(passed: number, seen: number, rowHeight: number, count: number): RowRange {
  const from = Math.max(0, Math.min(count, Math.floor(passed / rowHeight) - BEYOND));
  const to = Math.max(from, Math.min(count, Math.ceil((passed + seen) / rowHeight) + BEYOND));
  return { from, to };
}
