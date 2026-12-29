// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

/** Marks the page with `data-rest` while its window is hidden, minimised or not in front: what moves for as long as
 *  work goes on stands still then (`motion.css`), and the virtual machines have the processor to themselves. */
export function restWhenBehind(): void {
  const mark = () => document.documentElement.toggleAttribute("data-rest", document.hidden || !document.hasFocus());
  for (const event of ["focus", "blur"]) window.addEventListener(event, mark);
  document.addEventListener("visibilitychange", mark);
  mark();
}
