// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Copy, ExternalLink, RefreshCw } from "lucide-react";
import { api, errorMessage, type Device, type Registration } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { useToast } from "@/shared/ui/toaster";
import { Working } from "@/shared/ui/working";

/** The registration helper of a device that is not Play Protect certified: its Google Services Framework id,
 *  copied for Google's registration page, which the user opens when sign-in asks for it. */
export function RegistrationDialog({ device, onClose }: { device: Device | null; onClose: () => void }) {
  const toast = useToast();
  const [registration, setRegistration] = React.useState<Registration | null>(null);
  const [error, setError] = React.useState<string | null>(null);

  const load = React.useCallback(async (id: string) => {
    setError(null);
    try {
      setRegistration(await api.googleRegistration(id));
    } catch (cause) {
      setError(errorMessage(cause));
    }
  }, []);
  React.useEffect(() => {
    setRegistration(null);
    if (device) void load(device.id);
  }, [device, load]);

  const copy = async (id: string) => {
    await navigator.clipboard.writeText(id);
    toast("Device id copied");
  };

  return (
    <Dialog
      open={device !== null}
      onOpenChange={(open) => !open && onClose()}
      title="Google registration"
      description="Google asks to register a device that is not Play Protect certified before it lets you sign in. Paste the device id on Google's page, wait a few minutes, then sign in."
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Close
          </Button>
          <Button onClick={() => api.openRegistrationPage().catch((cause) => toast(errorMessage(cause), "error"))}>
            <ExternalLink /> Open Google's page
          </Button>
        </>
      }
    >
      {device && !registration && !error && <Working>Asking the device…</Working>}
      {registration && registration.gsf_id && (
        <div className="flex items-center justify-between gap-3 rounded-[14px] border border-white/[0.12] bg-ink/45 px-4 py-3">
          <span className="font-mono text-[14px] break-all select-text">{registration.gsf_id}</span>
          <Button size="sm" variant="secondary" onClick={() => copy(registration.gsf_id ?? "")}>
            <Copy /> Copy
          </Button>
        </div>
      )}
      {registration && !registration.gsf_id && device && (
        <div className="flex items-center justify-between gap-3 text-[13px] text-text-2">
          <span>The device has not checked in with Google yet: keep it running for a minute and try again.</span>
          <Button size="sm" variant="secondary" onClick={() => load(device.id)}>
            <RefreshCw /> Again
          </Button>
        </div>
      )}
    </Dialog>
  );
}
