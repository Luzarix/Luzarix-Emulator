// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** A start refused because of the device's proxy (ADR 0049). No imports: `node --test` runs it as it is. */

const MEMBER = "config.network.proxy_id";

/** What to say about it, or `null` when the refusal has another reason. */
export function proxyRefusal(error: unknown): string | null {
  const refused = error as { kind?: string; detail?: string | null; message?: string } | null;
  if (typeof refused !== "object" || refused?.detail !== MEMBER) return null;
  if (refused.kind === "not_found") return "Not started: its proxy is not in the list any more. Choose another one in the device’s settings.";
  // The service's own words begin the same way; what matters is what follows.
  const reason = (refused.message ?? "").replace(/^the proxy cannot be used:?\s*/i, "");
  return `Not started, because its proxy cannot be used${reason && `: ${reason}`}.`;
}
