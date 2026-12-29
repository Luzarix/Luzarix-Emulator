// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";

/** Kept free between the last row and the window's edge. */
const EDGE = 16;

/** Whether the place of the next device ends a row that is begun already and wholly in sight: it makes no row of its own,
 *  and the window's edge does not cut it. `count`: the cards before it in the grid. */
export function useRoomForNext(count: number) {
  const grid = React.useRef<HTMLDivElement>(null);
  const [room, setRoom] = React.useState(false);
  React.useLayoutEffect(() => {
    const element = grid.current;
    if (!element) return;
    const measure = () => {
      const last = element.children[count - 1] as HTMLElement | undefined;
      const columns = getComputedStyle(element).gridTemplateColumns.split(" ").length;
      if (!last || count % columns === 0) return setRoom(false);
      const top = element.getBoundingClientRect().top + (element.closest(".lx-scroll")?.scrollTop ?? 0);
      // Not where it is drawn: a card that has just come still moves.
      setRoom(top + last.offsetTop - element.offsetTop + last.offsetHeight <= window.innerHeight - EDGE);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    window.addEventListener("resize", measure);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [count]);
  return { grid, room };
}
