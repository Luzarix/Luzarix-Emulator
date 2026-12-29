// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { rowsInSight, type RowRange } from "./row-range";

/** What a list draws before it is measured. */
const FIRST: RowRange = { from: 0, to: 20 };

function scrollerOf(element: HTMLElement): HTMLElement {
  for (let parent = element.parentElement; parent; parent = parent.parentElement) {
    if (/auto|scroll/.test(getComputedStyle(parent).overflowY)) return parent;
  }
  return document.documentElement;
}

/** For a list of any length with rows of one height: the rows to draw, and the room of the others as `style` of the
 *  list, so that it is as high, and scrolls, as if all were there. */
export function useRowWindow(list: React.RefObject<HTMLElement | null>, count: number, rowHeight: number) {
  const [range, setRange] = React.useState(FIRST);
  React.useLayoutEffect(() => {
    const element = list.current;
    if (!element) return;
    const scroller = scrollerOf(element);
    const measure = () => {
      const passed = scroller.getBoundingClientRect().top - element.getBoundingClientRect().top;
      const next = rowsInSight(passed, scroller.clientHeight, rowHeight, count);
      setRange((current) => (current.from === next.from && current.to === next.to ? current : next));
    };
    measure();
    scroller.addEventListener("scroll", measure, { passive: true });
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    return () => {
      scroller.removeEventListener("scroll", measure);
      observer.disconnect();
    };
  }, [list, count, rowHeight]);
  const from = Math.min(range.from, count);
  const to = Math.min(range.to, count);
  return { from, to, style: { paddingTop: from * rowHeight, paddingBottom: (count - to) * rowHeight } };
}
