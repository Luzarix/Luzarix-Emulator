// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Button } from "./button";

/** A list that is not empty, narrowed to nothing: why, and the way back to all of it. */
export function NothingFound({ title, children, all, onClear }: { title: string; children?: React.ReactNode; all: string; onClear: () => void }) {
  return (
    <div className="grid animate-rise place-items-center pt-16 text-center text-[13px] text-text-2">
      <p className="text-[16px] font-semibold text-foreground">{title}</p>
      {children && <p className="mt-1 max-w-[460px]">{children}</p>}
      <Button variant="secondary" size="sm" className="mt-4" onClick={onClear}>
        {all}
      </Button>
    </div>
  );
}
