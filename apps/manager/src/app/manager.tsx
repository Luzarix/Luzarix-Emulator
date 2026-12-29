// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Layers, RotateCw, Route, Settings, Smartphone } from "lucide-react";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Ground } from "@/shared/ui/ground";
import { Logo } from "@/shared/ui/logo";
import { CoverTarget } from "@/shared/ui/page-body";
import { TitleBar } from "@/shared/ui/title-bar";
import { DevicesPage } from "@/features/devices/devices-page";
import { countDevices } from "@/features/devices/summary";
import { useLibrary } from "@/features/devices/use-library";
import { useFirstRun } from "@/features/first-run/use-first-run";
import { ImagesPage } from "@/features/images/images-page";
import { usePrepare } from "@/features/images/use-prepare";
import { useRecipe } from "@/features/images/use-recipe";
import type { DeviceStart } from "@/features/devices/create-device-dialog";
import { ProxiesPage } from "@/features/proxies/proxies-page";
import { useProxies } from "@/features/proxies/proxies-provider";
import { VcRuntimeDialog } from "@/features/prerequisites/vc-runtime-dialog";
import { SettingsPage } from "@/features/settings/settings-page";
import { PageTabs, type PageTab } from "./page-tabs";

export type Page = "devices" | "proxies" | "images" | "settings";

const PAGES: PageTab<Page>[] = [
  { page: "devices", label: "Devices", icon: Smartphone },
  { page: "proxies", label: "Proxies", icon: Route },
  { page: "images", label: "Images", icon: Layers },
  { page: "settings", label: "Settings", icon: Settings },
];

/** The manager window: devices, proxies, images and settings. */
export function Manager() {
  const library = useLibrary();
  const { overview, error, refresh } = library;
  const firstRun = useFirstRun(library);
  const prepare = usePrepare(library);
  const recipe = useRecipe(library);
  // "Create a device with it": the devices page opens its dialog with this.
  const [start, setStart] = React.useState<DeviceStart | null>(null);
  const [asked, setPage] = React.useState<Page>("devices");
  const proxies = useProxies();
  React.useEffect(() => void (proxies.asked && setPage("proxies")), [proxies.asked]);
  // A service older than the list of proxies has no such page.
  const tabs = proxies.supported ? PAGES : PAGES.filter((tab) => tab.page !== "proxies");
  const page = tabs.some((tab) => tab.page === asked) ? asked : "devices";
  const { running, starting } = countDevices(overview?.devices ?? []);
  const [covered, setCovered] = React.useState(false);
  const none = overview?.devices.length === 0;
  // The page holds nothing but the invitation to make a first device.
  const inviting = page === "devices" && none && overview.runtime.ready && overview.images.length > 0;

  return (
    <div className="relative flex h-full flex-col overflow-hidden">
      <Ground lit={running + starting > 0 || none} high={inviting} back={covered} />
      <TitleBar height={56} className="relative pr-2 pl-5" center={<PageTabs tabs={tabs} value={page} onChange={setPage} />}>
        <Logo className="size-7" />
        <span className="text-[14px] font-semibold tracking-tight whitespace-nowrap">
          Luzarix <span className="lx-aurora-text">Emulator</span>
        </span>
      </TitleBar>
      {error && (
        <Alert
          tone="danger"
          title={overview ? undefined : "The devices cannot be shown"}
          className="relative mx-8 mt-4 animate-rise"
          action={
            <Button size="sm" variant="secondary" onClick={() => void refresh()}>
              <RotateCw /> Try again
            </Button>
          }
        >
          {error}
        </Alert>
      )}
      <CoverTarget value={setCovered}>
      <main key={page} className="relative min-h-0 flex-1 animate-fade-in">
        {page === "devices" && !(error && !overview) && (
          <DevicesPage
            library={library}
            firstRun={firstRun}
            onOpenSettings={() => setPage("settings")}
            onOpenImages={() => setPage("images")}
            start={start}
            onStarted={() => setStart(null)}
          />
        )}
        {page === "proxies" && <ProxiesPage devices={overview?.devices ?? []} onDevicesChanged={() => void refresh()} />}
        {page === "images" && (
          <ImagesPage
            overview={overview}
            prepare={prepare}
            recipe={recipe}
            onCreateDevice={(layer, image) => (setStart({ layer: layer.id, image }), setPage("devices"))}
          />
        )}
        {page === "settings" && <SettingsPage library={library} />}
      </main>
      </CoverTarget>
      <VcRuntimeDialog onInstalled={() => void refresh()} />
    </div>
  );
}
