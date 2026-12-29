// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Where in the text the member the service refused is. No imports: `node --test` runs it as it is. */

export interface Refused {
  /** A member path (`cpu.count`, `image`) or a bare name from the message; `null` when the service named none. */
  member: string | null;
  line: number | null;
}

/** `detail` is a path (`config.image`) or, for params that do not decode, a text naming the member in backticks. */
export function memberOfError(detail: string | null | undefined): string | null {
  if (!detail) return null;
  const path = /^config\.([a-z0-9_.]+)$/.exec(detail);
  if (path) return path[1] ?? null;
  const named = /(?:unknown field|missing field|unknown variant|duplicate field) `([^`]+)`/.exec(detail);
  return named?.[1] ?? null;
}

/** The line of the member: its keys in order, else the string value of that name (an unknown variant). */
export function lineOfMember(text: string, member: string): number | null {
  let from = 0;
  let found = -1;
  for (const key of member.split(".")) {
    const at = text.indexOf(`"${key}"`, from);
    if (at < 0) break;
    found = at;
    from = at + key.length + 2;
  }
  return found < 0 ? null : text.slice(0, found).split("\n").length;
}

export function refusedMember(text: string, detail: string | null | undefined): Refused {
  const member = memberOfError(detail);
  return { member, line: member ? lineOfMember(text, member) : null };
}
