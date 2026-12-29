// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { NOTHING, onlyShown, ranged, toggled } from "./device-list";

/** The devices chosen on the page. `shown`: the ids of those on it, in their order. */
export function useSelection(shown: readonly string[]) {
  const [selection, setSelection] = React.useState(NOTHING);
  const kept = onlyShown(selection, shown);
  if (kept !== selection) setSelection(kept);
  const page = React.useRef(shown);
  page.current = shown;

  const choose = React.useCallback((id: string, range: boolean) => setSelection((now) => (range ? ranged(now, page.current, id) : toggled(now, id))), []);
  const only = React.useCallback((ids: readonly string[]) => setSelection({ chosen: new Set(ids), last: null }), []);
  const clear = React.useCallback(() => setSelection(NOTHING), []);
  const some = kept.chosen.size > 0;

  React.useEffect(() => {
    const pressed = (event: KeyboardEvent) => {
      // While something is typed, or a dialog or a menu is open, the keys belong to that.
      if (event.defaultPrevented || document.querySelector("[role=dialog], [role=menu]") || (event.target as Element | null)?.closest?.("input:not([type=checkbox]), textarea, select")) return;
      if (event.key === "Escape" && some) clear();
      if (event.key.toLowerCase() !== "a" || !event.ctrlKey || event.shiftKey || event.altKey || page.current.length < 2) return;
      event.preventDefault();
      only(page.current);
    };
    window.addEventListener("keydown", pressed);
    return () => window.removeEventListener("keydown", pressed);
  }, [some, clear, only]);
  return { chosen: kept.chosen, choose, only, clear };
}
