// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Segmented } from "@/shared/ui/segmented";
import { Group } from "../device-settings/group";
import type { ProxyKind } from "./proxies-ipc";
import { KINDS } from "./proxy-view";

const OPTIONS = (Object.keys(KINDS) as ProxyKind[]).map((value) => ({ value, label: KINDS[value], hint: value === "socks5" ? "also UDP" : "TCP only" }));

export function KindField({ label, value, onChange }: { label: string; value: ProxyKind; onChange: (kind: ProxyKind) => void }) {
  return (
    <Group label={label}>
      <Segmented label={label} value={value} options={OPTIONS} onChange={onChange} />
    </Group>
  );
}
