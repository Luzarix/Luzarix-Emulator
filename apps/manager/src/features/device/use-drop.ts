// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { transfers } from "./transfer-ipc";

/** A drag that leaves the web view for the screen surface (or back) enters again at once. */
const LEAVE_AFTER_MS = 120;

/** The files that hang over the window (null: none), and `onDrop` when they are let go. */
export function useDrop(onDrop: (paths: string[]) => void) {
  const [hovering, setHovering] = React.useState<string[] | null>(null);
  const drop = React.useRef(onDrop);
  drop.current = onDrop;

  React.useEffect(() => {
    let timer = 0;
    const stop = transfers.drags((notice) => {
      window.clearTimeout(timer);
      if (notice.type === "enter") {
        setHovering(notice.paths);
      } else if (notice.type === "leave") {
        timer = window.setTimeout(() => setHovering(null), LEAVE_AFTER_MS);
      } else {
        setHovering(null);
        drop.current(notice.paths);
      }
    });
    return () => {
      window.clearTimeout(timer);
      stop();
    };
  }, []);

  return hovering;
}
