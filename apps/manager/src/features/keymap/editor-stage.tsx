// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { cn } from "@/shared/lib/cn";
import { pointsOf, type Part } from "./edit";
import { keyLabel, keysOf, type Item, type Point } from "./keymap";

interface StageProps {
  /** A still picture of the screen; `null` while it is read or when there is none. */
  picture: string | null;
  /** Width over height of the upright picture. */
  aspect: number;
  items: Item[];
  selected: number | null;
  onSelect: (index: number) => void;
  onMove: (index: number, part: Part, to: Point) => void;
}

const percent = (n: number) => `${n * 100}%`;

/** What a marker says: the item's keys. */
function caption(item: Item): string {
  // A stick reads as its keys lie: up, left, down, right.
  const held = item.type === "stick" ? [item.up, item.left, item.down, item.right] : keysOf(item);
  const keys = held.map((key) => (key ? keyLabel(key) : "?"));
  if (item.type === "look") return `${keys[0]} look`;
  if (item.type === "button") return `${keys[0]} ${item.button.replace("BTN_", "")}`;
  return keys.join(" ");
}

/** The picture with the items on it, fitted into the room there is; items are dragged to their places. */
export function EditorStage({ picture, aspect, items, selected, onSelect, onMove }: StageProps) {
  const area = React.useRef<HTMLDivElement>(null);
  const [size, setSize] = React.useState({ width: 0, height: 0 });
  const drag = React.useRef<{ index: number; part: Part } | null>(null);

  React.useLayoutEffect(() => {
    const element = area.current;
    if (!element) return;
    const fit = () => {
      const { width, height } = element.getBoundingClientRect();
      const scale = Math.min(width / aspect, height);
      setSize({ width: scale * aspect, height: scale });
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, [aspect]);

  const move = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    const box = event.currentTarget.getBoundingClientRect();
    onMove(drag.current.index, drag.current.part, [(event.clientX - box.left) / box.width, (event.clientY - box.top) / box.height]);
  };

  return (
    <div ref={area} className="grid min-h-0 flex-1 place-items-center bg-black">
      <div style={size} className="relative overflow-hidden select-none" onPointerMove={move} onPointerUp={() => (drag.current = null)}>
        {picture ? <img src={picture} alt="" draggable={false} className="size-full" /> : <div className="size-full bg-surface-2" />}
        <svg className="pointer-events-none absolute inset-0 size-full">
          {items.map((item, index) =>
            item.type === "swipe" ? (
              <line key={index} x1={percent(item.from[0])} y1={percent(item.from[1])} x2={percent(item.to[0])} y2={percent(item.to[1])} className="stroke-brand-300" strokeWidth="2" strokeDasharray="5 4" />
            ) : item.type === "stick" ? (
              <circle key={index} cx={percent(item.at[0])} cy={percent(item.at[1])} r={item.radius * Math.min(size.width, size.height)} className="fill-brand-400/20 stroke-brand-300" />
            ) : null,
          )}
        </svg>
        {items.map((item, index) =>
          (item.type === "button" ? [{ part: "at" as Part, at: [0.08 + (index % 5) * 0.18, 0.05] as Point }] : pointsOf(item)).map(({ part, at }) => (
            <button
              type="button"
              key={`${index}-${part}`}
              onPointerDown={(event) => {
                event.currentTarget.releasePointerCapture(event.pointerId);
                onSelect(index);
                if (item.type !== "button") drag.current = { index, part };
              }}
              style={{ left: percent(at[0]), top: percent(at[1]) }}
              className={cn(
                "absolute min-h-8 max-w-[40%] min-w-8 -translate-x-1/2 -translate-y-1/2 cursor-grab truncate rounded-full border bg-ink/85 px-2.5 text-[12px] font-semibold whitespace-nowrap focus-visible:shadow-glow focus-visible:outline-none active:cursor-grabbing",
                index === selected ? "border-brand-300 bg-brand-600 text-white shadow-glow" : "border-white/45 text-foreground",
              )}
            >
              {part === "to" ? "→" : caption(item)}
            </button>
          )),
        )}
      </div>
    </div>
  );
}
