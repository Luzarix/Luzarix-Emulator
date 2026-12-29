// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The form's sections except the network's. A member left out shows as "Default (…)" and stays out. */

import type { HostCheck, ProfileDefaults } from "@/shared/lib/ipc";
import { AppsField } from "./apps-field";
import { member, withApp, withMember, withRoot, type Config } from "./draft";
import { GraphicsCards } from "./graphics-field";
import { CardField, ChoiceField, OnOffField, Pair, Switches, withCurrent } from "./group";
import { CpuField, MemoryField, ScreenField } from "./hardware-fields";
import { mostHz, POWER, presetOf, refreshChoices, SCREENS } from "./presets";
import { RecoveryFields } from "./recovery-fields";
import { RootField } from "./root-field";
import { WallpaperField } from "./wallpaper-field";

export interface SectionProps {
  config: Config;
  defaults: ProfileDefaults | null;
  change: (change: (config: Config) => Config) => void;
}

function Member({ label, hint, path, standard, config, change }: SectionProps & { label: string; hint?: string; path: string; standard?: boolean }) {
  const value = member(config, path) as boolean | undefined;
  return <OnOffField label={label} hint={hint} value={value} standard={standard} onChange={(next) => change((current) => withMember(current, path, next))} />;
}

function screenOf(config: Config): { value: string; custom?: string } {
  const [width, height, dpi] = ["width", "height", "dpi"].map((key) => member(config, `display.${key}`) as number | undefined);
  if (width === undefined && height === undefined && dpi === undefined) return { value: "" };
  const preset = presetOf({ width, height, dpi });
  return preset ? { value: preset.value } : { value: "custom", custom: `${width ?? "?"} × ${height ?? "?"}` };
}

function withScreen(config: Config, value: string): Config {
  if (value === "custom") return config;
  const preset = SCREENS.find((item) => item.value === value);
  return (["width", "height", "dpi"] as const).reduce((current, key) => withMember(current, `display.${key}`, preset?.[key]), config);
}

/** The size of the device, and what is built into it. */
export function HardwareSection(props: SectionProps & { rootSwitch: boolean }) {
  const { config, defaults, change } = props;
  const set = (path: string) => (value: number | undefined) => change((current) => withMember(current, path, value));
  const refresh = member(config, "display.refresh_hz") as number | undefined;
  const screen = screenOf(config);
  const width = (member(config, "display.width") as number | undefined) ?? defaults?.width;
  const height = (member(config, "display.height") as number | undefined) ?? defaults?.height;
  const limited = width !== undefined && height !== undefined && mostHz(width, height) < 120;
  return (
    <>
      <Pair>
        <CpuField value={member(config, "cpu.count") as number | undefined} standard={defaults?.cpus ?? "profile"} limit={defaults?.cpu_limit} onChange={set("cpu.count")} />
        <MemoryField value={member(config, "memory.size_mib") as number | undefined} standard={defaults?.memory_mib ?? "profile"} onChange={set("memory.size_mib")} />
        <ScreenField
          value={screen.value}
          custom={screen.custom}
          standard={defaults?.width && defaults.height ? `${defaults.width} × ${defaults.height}` : "the profile’s"}
          onChange={(value) => change((current) => withScreen(current, value))}
        />
        <ChoiceField
          label="Refresh rate"
          tall
          hint={limited ? `A screen of ${width} × ${height} allows up to ${refreshChoices(width, height).at(-1)} Hz.` : undefined}
          value={refresh === undefined ? "" : String(refresh)}
          standard={defaults?.refresh_hz ? `${defaults.refresh_hz} Hz` : "the profile’s"}
          options={withCurrent(refreshChoices(width, height), refresh).map((hz) => ({ value: String(hz), label: `${hz} Hz` }))}
          onChange={(value) => set("display.refresh_hz")(value === "" ? undefined : Number(value))}
        />
      </Pair>
      <Switches pairs>
        <Member {...props} label="Sound" path="devices.sound" standard={defaults?.sound} />
        <Member {...props} label="Gamepad" path="devices.gamepad" standard={defaults?.gamepad} />
        <Member {...props} label="Memory balloon" hint="Memory that Android frees goes back to this computer." path="devices.balloon" standard={defaults?.balloon} />
        <RootField supported={props.rootSwitch} on={config.root !== false} onChange={(on) => change((current) => withRoot(current, on))} />
      </Switches>
    </>
  );
}

/** What draws the device, and what decodes its video. */
export function GraphicsSection(props: SectionProps & { host: HostCheck | null; video?: string }) {
  const { config, defaults, change, host, video } = props;
  return (
    <>
      <GraphicsCards value={(member(config, "gpu.mode") as string | undefined) ?? ""} host={host} onChange={(value) => change((current) => withMember(current, "gpu.mode", value || undefined))} />
      <Switches>
        <Member {...props} label="Video on the graphics card" hint="Android’s own decoders need less of the processor today." path="devices.video_decoding" standard={defaults?.video_decoding} />
      </Switches>
      {video && <p className="-mt-2 text-[12px] leading-snug text-text-3">{video}</p>}
    </>
  );
}

export function LookSection(props: SectionProps & { wallpapers: string[]; apps: string[] }) {
  const { config, change, wallpapers, apps } = props;
  const chosen = (member(config, "wallpaper") as string | undefined) ?? "";
  const offered = chosen && !wallpapers.includes(chosen) ? [...wallpapers, chosen] : wallpapers;
  return (
    <>
      <WallpaperField value={chosen} offered={offered} onChange={(next) => change((current) => withMember(current, "wallpaper", next || undefined))} />
      <AppsField
        offered={apps}
        picked={Array.isArray(config.apps) ? config.apps.map(String) : []}
        onChange={(name, on) => change((current) => withApp(current, name, on))}
      />
      <Switches>
        <Member {...props} label="Keep the screen on" hint="No screen timeout and no lock screen." path="display.keep_on" standard={false} />
      </Switches>
    </>
  );
}

export function PowerSection({ config, defaults, change }: SectionProps) {
  return (
    <>
      <CardField
        label="Power mode"
        value={(member(config, "power_mode") as string | undefined) ?? ""}
        standard={defaults?.power_mode}
        options={POWER}
        onChange={(value) => change((current) => withMember(current, "power_mode", value || undefined))}
      />
      <RecoveryFields config={config} change={change} />
    </>
  );
}
