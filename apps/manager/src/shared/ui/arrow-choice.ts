// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";

const STEP: Record<string, number> = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 };

/** The key handler of a `radiogroup`: arrow keys move the choice, and the focus with it. */
export function arrowChoice<T>(values: readonly T[], chosen: T, onChange: (value: T) => void) {
  return (event: React.KeyboardEvent<HTMLElement>) => {
    const step = STEP[event.key];
    if (!step) return;
    event.preventDefault();
    const target = (Math.max(values.indexOf(chosen), 0) + step + values.length) % values.length;
    onChange(values[target]);
    event.currentTarget.querySelectorAll<HTMLElement>("[role=radio]")[target]?.focus();
  };
}
