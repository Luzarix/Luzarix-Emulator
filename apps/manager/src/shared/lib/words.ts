// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Words of the service as people read them. No imports: `node --test` runs it as it is. */

/** The service marks names of settings as Markdown code (`guest-cpu`): the interface shows them without the marks. */
export function plain(text: string): string {
  return text.replace(/(`+)([^`\n]+)\1/g, "$2");
}
