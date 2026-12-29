// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { BUTTON_NAMES } from "../device/gamepad";
import { assigned, moved, newItem, TYPES, type ItemType } from "./edit";
import { EditorStage } from "./editor-stage";
import { ItemPanel } from "./item-panel";
import { emptyMap, MAX_ITEMS, parseMap, problemOf, textOfMap, type Item, type Keymap } from "./keymap";
import { keymapIpc } from "./keymap-ipc";

/** A still picture of the device's screen, to place the items on. */
function useStill(id: string): string | null {
  const [url, setUrl] = React.useState<string | null>(null);
  React.useEffect(() => {
    let current = true;
    let made: string | null = null;
    keymapIpc
      .still(id)
      .then((bytes) => {
        if (!current) return;
        made = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        setUrl(made);
      })
      .catch(() => undefined);
    return () => {
      current = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [id]);
  return url;
}

interface EditorProps {
  device: string;
  app: string;
  /** The app's map, `null` when it has none or it could not be read (`broken` says why). */
  map: Keymap | null;
  broken: string | null;
  aspect: number;
  onClose: (saved: boolean) => void;
}

/** The key map editor, over the device window's screen area: the items lie on a still picture of the screen. */
export function KeymapEditor({ device, app, map, broken, aspect, onClose }: EditorProps) {
  const picture = useStill(device);
  const [items, setItems] = React.useState<Item[]>(map?.items ?? []);
  const [selected, setSelected] = React.useState<number | null>(null);
  const [waiting, setWaiting] = React.useState<string | null>(null);
  const [problem, setProblem] = React.useState<string | null>(broken && `The kept map could not be read: ${broken}`);
  const draft = (): Keymap => ({ ...(map ?? emptyMap(app)), items });

  const select = React.useCallback((index: number | null) => {
    setSelected(index);
    setWaiting(null);
  }, []);
  const change = (next: Item[]) => {
    setProblem(null);
    setItems(next);
  };
  const add = (type: ItemType) => {
    if (items.length >= MAX_ITEMS) return;
    change([...items, newItem(type)]);
    setSelected(items.length);
    setWaiting(type === "stick" ? null : "key");
  };
  const fail = (cause: unknown) => setProblem(errorMessage(cause));
  const save = async () => {
    const found = problemOf(draft(), BUTTON_NAMES);
    if (found) return setProblem(found);
    await keymapIpc.save(app, textOfMap(draft())).then(() => onClose(true), fail);
  };
  const importMap = async () => {
    try {
      const text = await keymapIpc.importFile();
      if (text !== null) {
        change(parseMap(text, app, BUTTON_NAMES).items);
        select(null);
      }
    } catch (cause) {
      fail(cause);
    }
  };
  const item = selected === null ? undefined : items[selected];

  return (
    <div className="absolute inset-0 z-10 flex flex-col bg-ink">
      <EditorStage
        picture={picture}
        aspect={aspect}
        items={items}
        selected={selected}
        onSelect={select}
        onMove={(index, part, to) => change(items.map((held, i) => (i === index ? moved(held, part, to) : held)))}
      />
      <div className="flex max-h-[55%] shrink-0 flex-col gap-3 overflow-y-auto border-t border-white/[0.1] bg-[linear-gradient(180deg,var(--lx-surface-2),var(--lx-surface-1))] px-3.5 py-3">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="mr-1 text-[13px] font-medium">Add</span>
          {TYPES.map(({ type, label, hint }) => (
            <Button key={type} size="sm" variant="secondary" title={hint} onClick={() => add(type)}>
              {label}
            </Button>
          ))}
        </div>
        {item && selected !== null && (
          <ItemPanel
            item={item}
            waiting={waiting}
            onWait={setWaiting}
            onKey={(member, code) => {
              change(assigned(items, selected, member, code));
              setWaiting(null);
            }}
            onChange={(next) => change(items.map((held, i) => (i === selected ? next : held)))}
            onDelete={() => {
              change(items.filter((_, i) => i !== selected));
              select(null);
            }}
          />
        )}
        {problem && (
          <Alert tone="danger" className="px-3 py-2">
            {problem}
          </Alert>
        )}
        <div className="flex flex-wrap items-center gap-1.5 border-t border-white/[0.09] pt-3">
          <Button size="sm" variant="ghost" onClick={() => void importMap()}>
            Import
          </Button>
          <Button size="sm" variant="ghost" onClick={() => void keymapIpc.exportFile(`${app}.keymap.json`, textOfMap(draft())).catch(fail)}>
            Export
          </Button>
          <span className="flex-1" />
          <Button size="sm" variant="ghost" onClick={() => onClose(false)}>
            Cancel
          </Button>
          <Button size="sm" onClick={() => void save()}>
            Save
          </Button>
        </div>
      </div>
    </div>
  );
}
