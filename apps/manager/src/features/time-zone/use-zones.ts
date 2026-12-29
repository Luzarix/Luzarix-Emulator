// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { steps, type Zone } from "./zones";

/** The offsets of the list change twice a year: one that was made this day is good. */
const KEPT_MS = 86_400_000;
const SLICE_MS = 6;

let made: { zones: Zone[]; at: number } | undefined;

/** Every time zone. Some 700 questions to the web view: asked a few at a time, so that the dialog opens without a jerk. */
export function useZones(): readonly Zone[] | null {
  const [zones, setZones] = React.useState(() => (made && Date.now() - made.at < KEPT_MS ? made.zones : null));
  React.useEffect(() => {
    if (zones) return;
    const work = steps(new Date());
    let timer = 0;
    const slice = () => {
      const ends = performance.now() + SLICE_MS;
      let step = work.next();
      while (!step.done && performance.now() < ends) step = work.next();
      if (!step.done) return void (timer = window.setTimeout(slice, 0));
      made = { zones: step.value, at: Date.now() };
      setZones(step.value);
    };
    // After the dialog has come up.
    timer = window.setTimeout(slice, 300);
    return () => window.clearTimeout(timer);
  }, [zones]);
  return zones;
}
