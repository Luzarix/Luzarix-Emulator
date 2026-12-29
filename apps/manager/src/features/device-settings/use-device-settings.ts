// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The settings dialog's state: the draft of one device's configuration, saving it and what the service refused. */

import * as React from "react";
import { api, errorMessage, type CommandError, type Country, type HostCheck, type ProfileInfo } from "@/shared/lib/ipc";
import { changeForm, changeText, isChanged, onlyProxyChanged, openDraft, type Config, type Draft } from "./draft";
import { refusedMember, type Refused } from "./errors";
import { defaultsOf } from "./usage";

export interface Refusal extends Refused {
  message: string;
}

/** What the fields need beside the configuration: defaults, operators, the host's graphics. */
function useChoices(profile: unknown, open: boolean) {
  const [profiles, setProfiles] = React.useState<ProfileInfo[]>([]);
  const [countries, setCountries] = React.useState<Country[]>([]);
  const [host, setHost] = React.useState<HostCheck | null>(null);
  React.useEffect(() => {
    if (!open) return;
    api.networkCatalog().then(setCountries).catch(() => setCountries([]));
    api.hostCheck().then(setHost).catch(() => setHost(null));
    api.profiles().then(setProfiles).catch(() => setProfiles([]));
  }, [open]);
  return { defaults: defaultsOf(profiles, profile), countries, host };
}

export function useDeviceSettings(id: string | null) {
  const [draft, setDraft] = React.useState<Draft | null>(null);
  const [saved, setSaved] = React.useState<Config | null>(null);
  const [refusal, setRefusal] = React.useState<Refusal | null>(null);
  const [saving, setSaving] = React.useState(false);

  React.useEffect(() => {
    let current = true;
    setDraft(null);
    setSaved(null);
    setRefusal(null);
    if (id) {
      api.getDeviceConfig(id).then(
        (view) => current && (setSaved(view.config), setDraft(openDraft(view.config))),
        (cause) => current && setRefusal({ message: errorMessage(cause), member: null, line: null }),
      );
    }
    return () => {
      current = false;
    };
  }, [id]);

  const edit = (next: (draft: Draft) => Draft) => {
    setRefusal(null);
    setDraft((current) => current && next(current));
  };

  /** `true` when the service took the configuration. */
  const save = async (): Promise<Refusal | true> => {
    if (!id || !draft) return { message: "Nothing to save", member: null, line: null };
    setSaving(true);
    try {
      await api.updateDeviceConfig(id, draft.config);
      return true;
    } catch (cause) {
      const detail = (cause as CommandError | null)?.detail;
      const place = refusedMember(draft.text, detail);
      // Without a member to point at, the detail is all that says what was wrong.
      const said = errorMessage(cause);
      // Some refusals name the detail themselves ("… belongs to luzctl").
      const message = !place.member && detail && !said.includes(detail) ? `${said}: ${detail}` : said;
      const refused = { message, ...place };
      setRefusal(refused);
      return refused;
    } finally {
      setSaving(false);
    }
  };

  const choices = useChoices(draft?.config.profile, id !== null);
  return {
    ...choices,
    draft,
    refusal,
    saving,
    changed: draft !== null && saved !== null && isChanged(draft, saved),
    /** Nothing but the proxy differs: the service takes that while the device runs. */
    proxyOnly: draft !== null && saved !== null && onlyProxyChanged(draft, saved),
    change: (change: (config: Config) => Config) => edit((current) => changeForm(current, change)),
    write: (text: string) => edit((current) => changeText(current, text)),
    save,
  };
}

export type DeviceSettings = ReturnType<typeof useDeviceSettings>;
