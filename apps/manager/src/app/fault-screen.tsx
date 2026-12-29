// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { TitleBar } from "@/shared/ui/title-bar";

/** Takes the place of an interface that failed: the window would be empty without it, and could not even be closed. */
export class FaultScreen extends React.Component<{ children: React.ReactNode }, { fault: string | null }> {
  state = { fault: null };

  static getDerivedStateFromError(error: unknown) {
    return { fault: String(error) };
  }

  render() {
    const { fault } = this.state;
    if (fault === null) return this.props.children;
    return (
      <div className="flex h-full flex-col bg-ink text-foreground">
        <TitleBar>
          <h1 className="text-[13px] font-medium">Luzarix Emulator</h1>
        </TitleBar>
        <main className="grid flex-1 place-items-center overflow-y-auto p-6">
          <Alert tone="danger" title="This window stopped working" className="w-full max-w-[520px]">
            <p>Your devices are not affected: they go on as they are.</p>
            <p className="mt-2 font-mono text-[12px] select-text">{fault}</p>
            <Button size="sm" className="mt-3" onClick={() => window.location.reload()}>
              Open it again
            </Button>
          </Alert>
        </main>
      </div>
    );
  }
}
