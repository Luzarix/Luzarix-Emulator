// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { getCurrentWindow } from "@tauri-apps/api/window";
import { TooltipProvider } from "@/shared/ui/tooltip";
import { Toaster } from "@/shared/ui/toaster";
import { DeviceWindow } from "@/features/device/device-window";
import { DiagnosisProvider } from "@/features/diagnosis/diagnosis-provider";
import { ProxiesProvider } from "@/features/proxies/proxies-provider";
import { SavedProvider } from "@/features/saved/saved-provider";
import { Manager } from "./manager";

const DEVICE_WINDOW = "device-";

/** One bundle for every window: a window labelled `device-<uuid>` shows that device, `main` the manager. */
export function App() {
  const label = getCurrentWindow().label;
  const device = label.startsWith(DEVICE_WINDOW) ? label.slice(DEVICE_WINDOW.length) : null;
  return (
    <TooltipProvider>
      {device ? (
        // No corner messages here: the screen would hide them. The window has a strip of its own.
        <DeviceWindow id={device} />
      ) : (
        <Toaster>
          <DiagnosisProvider>
            <ProxiesProvider>
              <SavedProvider>
                <Manager />
              </SavedProvider>
            </ProxiesProvider>
          </DiagnosisProvider>
        </Toaster>
      )}
    </TooltipProvider>
  );
}
