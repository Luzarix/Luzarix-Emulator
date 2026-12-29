// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { DiagnosisDialog, type DiagnosisTarget } from "./diagnosis-dialog";

const Open = React.createContext<(device: DiagnosisTarget) => void>(() => {});

/** The manager window's one dialog, opened from a card's menu or from a message about a failure. */
export function DiagnosisProvider({ children }: { children: React.ReactNode }) {
  const [device, setDevice] = React.useState<DiagnosisTarget | null>(null);
  return (
    <Open.Provider value={setDevice}>
      {children}
      {device && <DiagnosisDialog device={device} onClose={() => setDevice(null)} />}
    </Open.Provider>
  );
}

export const useDiagnosis = () => React.useContext(Open);
