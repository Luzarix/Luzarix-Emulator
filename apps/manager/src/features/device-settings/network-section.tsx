// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Country } from "@/shared/lib/ipc";
import { useProxies } from "../proxies/proxies-provider";
import { throughOf } from "../time-zone/automatic";
import { TimeZoneField } from "../time-zone/time-zone-field";
import { DeviceProxyField } from "./device-proxy-field";
import { isObject, member, withCountry, withMember, withNetworkMode, type NetworkMode } from "./draft";
import { homeCountry } from "./home-country";
import { Connection, NetworkFields } from "./network-fields";
import type { SectionProps } from "./sections";

export function NetworkSection({ config, change, countries, on }: SectionProps & { countries: Country[]; on: boolean }) {
  const text = (path: string) => (member(config, path) as string | undefined) ?? "";
  const mode = text("network.mode");
  const set = (path: string) => (value: string) => change((current) => withMember(current, path, value || undefined));
  const { supported, find, checks } = useProxies();
  return (
    <>
      <Connection>
        <NetworkFields
          mode={mode}
          omits
          country={text("network.country")}
          operator={text("network.operator")}
          generation={text("network.generation")}
          countries={countries}
          anyGeneration
          onMode={(next) => {
            // Wi-Fi with a proxy has to be written: leaving the network out would drop the proxy.
            const mode = next || (member(config, "network.proxy") || member(config, "network.proxy_id") ? "wifi" : undefined);
            change((current) => withNetworkMode(current, mode as NetworkMode | undefined, homeCountry(navigator.languages, countries)));
          }}
          onCountry={(country) => change((current) => withCountry(current, country))}
          onOperator={set("network.operator")}
          onGeneration={set("network.generation")}
        />
        {mode !== "none" && <DeviceProxyField config={config} change={change} on={on} />}
      </Connection>
      {/* A service without the list of proxies is older than the choice of a time zone. */}
      {supported && <TimeZoneField value={text("time_zone")} through={throughOf(isObject(config.network) ? config.network : undefined, find, checks.checking)} onChange={set("time_zone")} />}
    </>
  );
}
