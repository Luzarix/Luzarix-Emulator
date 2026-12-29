// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, type Country, type Device, type Graphics, type HostCheck, type Image, type Layer, type Network, type ProfileInfo } from "@/shared/lib/ipc";
import { fits, googleLayer } from "../google/google";
import { homeCountry } from "../device-settings/home-country";
import { presetOf, profileOf, SCREENS, type ScreenSize } from "../device-settings/presets";
import { atLeast, automaticSize } from "../device-settings/sizes";
import { canSwitchRoot, defaultsOf, optionalApps } from "../device-settings/usage";
import { preparedChoice, preparedParam } from "../images/prepare-state";
import { recipeLayers } from "../images/recipe-view";

const GOOGLE_CPUS = 4;
const GOOGLE_MEMORY_MIB = 4096;
/** The profile of a device when none is chosen. */
export const STANDARD_PROFILE = "testing";

/** What the dialog is opened with from elsewhere: a layer of the user's own, and the image it was built for. */
export interface DeviceStart {
  layer: string;
  /** Empty: whichever fits the layer. */
  image: string;
}

export interface DraftSource {
  open: boolean;
  images: Image[];
  existing: Device[];
  /** The user's layers: the Google services package is offered when there is one that fits the image. */
  layers: Layer[];
  /** The service has prepared disks (lea/1 1.9). */
  canPrepare: boolean;
  start?: DeviceStart | null;
}

type NetworkMode = Network["mode"];

/** What the dialog asks the service once per opening. */
function useOffers() {
  const [profiles, setProfiles] = React.useState<ProfileInfo[]>([]);
  const [countries, setCountries] = React.useState<Country[]>([]);
  const [host, setHost] = React.useState<HostCheck | null>(null);
  const ask = React.useCallback(() => {
    api.profiles().then(setProfiles).catch(() => setProfiles([]));
    api.networkCatalog().then(setCountries).catch(() => setCountries([]));
    api.hostCheck().then(setHost).catch(() => setHost(null));
  }, []);
  return { profiles, countries, host, ask };
}

function useNetwork(countries: Country[]) {
  const [mode, setMode] = React.useState<NetworkMode>("wifi");
  const [picked, setPicked] = React.useState<string | null>(null);
  const country = picked ?? homeCountry(navigator.languages, countries);
  const [operator, setOperator] = React.useState("");
  const [generation, setGeneration] = React.useState("4g");
  /** A proxy of the service's list; empty: a direct connection. */
  const [proxy, setProxy] = React.useState("");
  /** One is typed and not added yet: a device made now would connect directly by accident. */
  const [unfinished, setUnfinished] = React.useState(false);
  const chosen = (): Network => {
    if (mode === "none") return { mode };
    const through = proxy ? { proxy_id: proxy } : {};
    return mode === "mobile" ? { mode, country, operator, generation, ...through } : { mode, ...through };
  };
  const chooseCountry = (value: string) => (setPicked(value), setOperator(""));
  return { mode, country, operator, generation, proxy, unfinished, setMode, chooseCountry, setOperator, setGeneration, setProxy, setUnfinished, chosen };
}

/** The choices of "New device" and what follows from them; `submit` creates it. */
export function useDeviceDraft({ open, images, existing, layers, canPrepare, start }: DraftSource) {
  const [name, setName] = React.useState("");
  const [image, setImage] = React.useState("");
  const [screen, setScreen] = React.useState<ScreenSize>(SCREENS[0]);
  const [usage, setUsage] = React.useState<string | null>(null);
  const [powerMode, setPowerMode] = React.useState("");
  const [rootOff, setRootOff] = React.useState(false);
  const [apps, setApps] = React.useState<string[]>([]);
  // `undefined`: not chosen, the service decides (ADR 0046).
  const [cpus, setCpus] = React.useState<number | undefined>(undefined);
  const [memoryMib, setMemoryMib] = React.useState<number | undefined>(undefined);
  const [withGoogle, setWithGoogle] = React.useState(false);
  const [ownLayer, setOwnLayer] = React.useState("");
  const [fromPrepared, setFromPrepared] = React.useState(true);
  const [graphics, setGraphics] = React.useState<Graphics>("auto");
  /** Empty: that of the place the device goes online from. */
  const [timeZone, setTimeZone] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  const [saving, setSaving] = React.useState(false);
  const { profiles, countries, host, ask } = useOffers();
  const network = useNetwork(countries);
  const { setProxy } = network;

  // Filled once per opening: the library refreshes while the dialog is open and must not reset the form.
  const wasOpen = React.useRef(false);
  React.useEffect(() => {
    if (open && !wasOpen.current) {
      setName(`Phone ${existing.length + 1}`);
      const made = layers.find((layer) => layer.id === start?.layer);
      setOwnLayer(made?.id ?? "");
      setImage(start?.image || (made && images.find((item) => fits(made, item))?.id) || images[0]?.id || "");
      setError(null);
      setFromPrepared(true);
      setUsage(null);
      setPowerMode("");
      setRootOff(false);
      setApps([]);
      setCpus(undefined);
      setMemoryMib(undefined);
      // The next device does not go the way of the last one by accident.
      setProxy("");
      setTimeZone("");
      ask();
    }
    wasOpen.current = open;
  }, [open, existing.length, images, layers, start, ask, setProxy]);
  // An image that disappears from the folder while the dialog is open falls back to the newest one.
  React.useEffect(() => {
    // Asked of the value being set, not of this render's: the opening above may just have chosen one.
    if (open) setImage((current) => (images.some((item) => item.id === current) ? current : (images[0]?.id ?? "")));
  }, [open, images, image]);

  const google = googleLayer(layers);
  const chosenImage = images.find((item) => item.id === image);
  const googleFits = google !== undefined && fits(google, chosenImage);
  const own = recipeLayers(layers);
  const withPackage = googleFits && withGoogle;
  // The user's own layer goes above Google's: it has the last word. The service says when it does not fit.
  const chosenLayers = [...(google && withPackage ? [google.id] : []), ...(own.some((layer) => layer.id === ownLayer) ? [ownLayer] : [])];
  const prepared = preparedChoice(canPrepare, chosenImage?.prepared !== undefined, chosenLayers.length);

  const rootSwitch = canSwitchRoot(chosenImage);
  // Another image that cannot switch root off: the switch goes back to on.
  React.useEffect(() => {
    if (!rootSwitch) setRootOff(false);
  }, [rootSwitch]);

  const offeredApps = optionalApps(chosenImage);
  const pickedApps = apps.filter((app) => offeredApps.includes(app));

  const chosen = defaultsOf(profiles, usage);
  const standard = chosen ?? defaultsOf(profiles, STANDARD_PROFILE);
  const automatic = automaticSize(host?.limits, standard, usage ?? STANDARD_PROFILE);
  // The chosen profile's screen stays offered when it is none of the presets.
  const size = chosen?.width && chosen.height && chosen.dpi ? { width: chosen.width, height: chosen.height, dpi: chosen.dpi } : null;
  const custom = size && !presetOf(size) ? size : null;

  const chooseUsage = (id: string) => {
    setUsage(id);
    const given = defaultsOf(profiles, id);
    if (!given) return;
    if (given.width && given.height && given.dpi) setScreen({ width: given.width, height: given.height, dpi: given.dpi });
    // The profile's own size again; Google's apps may need more than it gives.
    const next = automaticSize(host?.limits, given, id);
    setCpus(withPackage ? atLeast(undefined, next.cpus, Math.min(GOOGLE_CPUS, given.cpu_limit)) : undefined);
    setMemoryMib(withPackage ? atLeast(undefined, next.memory_mib, GOOGLE_MEMORY_MIB) : undefined);
    setPowerMode(given.power_mode ?? "");
  };

  const chooseScreen = (value: string) => {
    const next = value === "custom" ? custom : SCREENS.find((item) => item.value === value);
    if (next) setScreen(next);
  };

  // Google's apps leave Android short of processor and memory below 4 cores and 4 GB (ADR 0014).
  const chooseGoogle = (on: boolean) => {
    setWithGoogle(on);
    if (!on) return;
    setCpus((value) => atLeast(value, automatic.cpus, Math.min(GOOGLE_CPUS, chosen?.cpu_limit ?? GOOGLE_CPUS)));
    setMemoryMib((value) => atLeast(value, automatic.memory_mib, GOOGLE_MEMORY_MIB));
  };

  /** The device made, or `null` when the service refused (`error` says why). */
  const submit = async (): Promise<Device | null> => {
    setSaving(true);
    setError(null);
    try {
      return await api.createDevice({
        name,
        image,
        profile: profileOf(screen, cpus, memoryMib),
        network: network.chosen(),
        layers: chosenLayers,
        graphics,
        prepared: preparedParam(prepared, fromPrepared),
        usage: usage ?? undefined,
        power_mode: powerMode || undefined,
        root: rootOff && rootSwitch ? false : undefined,
        apps: pickedApps,
        time_zone: timeZone || undefined,
      });
    } catch (cause) {
      setError(errorMessage(cause));
      return null;
    } finally {
      setSaving(false);
    }
  };

  return {
    name, setName, image, setImage, images, screen, custom, chooseScreen, usage, chooseUsage, powerMode, setPowerMode,
    cpus, setCpus, memoryMib, setMemoryMib, automatic, standard, cpuLimit: chosen?.cpu_limit, graphics, setGraphics, network,
    timeZone, setTimeZone,
    google: { offered: google !== undefined, fits: googleFits, on: withPackage, choose: chooseGoogle },
    root: { supported: rootSwitch, off: rootOff, setOff: setRootOff },
    apps: {
      offered: offeredApps,
      picked: pickedApps,
      choose: (app: string, on: boolean) => setApps((current) => [...current.filter((other) => other !== app), ...(on ? [app] : [])]),
    },
    prepared: { choice: prepared, on: fromPrepared, set: setFromPrepared },
    own: { layers: own, value: ownLayer, choose: (layer: string) => (setOwnLayer(layer), setError(null)) },
    profiles, countries, host, error, saving, submit,
  };
}

export type DeviceDraftControl = ReturnType<typeof useDeviceDraft>;
