// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Popover } from "radix-ui";
import { Check, ChevronDown } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { SearchField } from "./search-field";

export interface PickOption {
  key: string;
  /** `lit`: under the pointer, or where the arrow keys are. */
  body: (lit: boolean) => React.ReactNode;
}

interface PickerProps extends Omit<ChoicesProps, "onChoose"> {
  /** The closed field: what is chosen. */
  children: React.ReactNode;
  className?: string;
  contentClassName?: string;
  /** The edge of the field the open list keeps to. */
  align?: "start" | "end";
  onChoose: (key: string) => void;
}

/** A closed field that says what is chosen; open, the list to choose from. For lists that can be long, or whose lines
 *  need more than a word; a few words are a `Select`. */
export function Picker({ label, chosen, options, search, footer, children, className, contentClassName, align = "start", onChoose }: PickerProps) {
  const [open, setOpen] = React.useState(false);
  return (
    // Modal: else the wheel does not scroll the list over a dialog.
    <Popover.Root open={open} onOpenChange={setOpen} modal>
      <Popover.Trigger
        className={cn(
          "relative flex w-full cursor-pointer items-center gap-3 rounded-[12px] border border-control bg-ink/60 px-3 text-left text-[13px] transition-[border-color,box-shadow] duration-180 ease-lx hover:border-brand-300/70 focus-visible:border-brand-400 focus-visible:shadow-glow focus-visible:outline-none data-[state=open]:border-brand-400",
          className,
        )}
      >
        <span className="sr-only">{label}: </span>
        {children}
        <ChevronDown aria-hidden className={cn("size-4 shrink-0 text-text-2 transition-[rotate] duration-180 ease-lx", open && "rotate-180")} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          aria-label={label}
          align={align}
          sideOffset={6}
          collisionPadding={12}
          // Not before: until now a dialog under the list holds the focus fast.
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            (event.currentTarget as HTMLElement).querySelector<HTMLElement>("input, [role=listbox]")?.focus();
          }}
          className={cn(
            "lx-float z-50 flex max-h-[min(380px,var(--radix-popover-content-available-height))] w-(--radix-popover-trigger-width) origin-(--radix-popover-content-transform-origin) animate-pop flex-col overflow-hidden rounded-[16px] focus:outline-none",
            contentClassName,
          )}
        >
          <Choices
            label={label}
            chosen={chosen}
            options={options}
            search={search}
            footer={footer && <span onClick={() => setOpen(false)}>{footer}</span>}
            onChoose={(key) => (setOpen(false), onChoose(key))}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

interface ChoicesProps {
  label: string;
  chosen: string;
  /** Those the search finds; all of them for an empty one. Kept between two renders (`useCallback`). */
  options: (search: string) => PickOption[];
  /** The name of the search field; absent: the list is short enough without one. */
  search?: string;
  /** Under the list, always in sight; pressed, it closes the list. */
  footer?: React.ReactNode;
  onChoose: (key: string) => void;
}

/** The open list. The focus stays in one place (the search, or the list itself); arrows move the lit row. */
function Choices({ label, chosen, options, search, footer, onChoose }: ChoicesProps) {
  const id = React.useId();
  const box = React.useRef<HTMLDivElement>(null);
  const [typed, setTyped] = React.useState("");
  const shown = React.useMemo(() => options(typed.trim()), [options, typed]);
  const [lit, setLit] = React.useState(() => Math.max(0, shown.findIndex((option) => option.key === chosen)));

  // In braces: newer web views answer a scroll with a promise, and React would call it to clean up.
  React.useLayoutEffect(() => {
    box.current?.children[lit]?.scrollIntoView({ block: "nearest" });
  }, [lit]);

  const move = (event: React.KeyboardEvent) => {
    const steps: Record<string, number> = { ArrowDown: lit + 1, ArrowUp: lit - 1, Home: 0, End: shown.length - 1, PageDown: lit + 6, PageUp: lit - 6 };
    // Home and End belong to the text while there is one.
    if (event.key in steps && !(typed && (event.key === "Home" || event.key === "End"))) {
      event.preventDefault();
      setLit(Math.max(0, Math.min(shown.length - 1, steps[event.key])));
    } else if (event.key === "Enter" && shown[lit]) {
      event.preventDefault();
      onChoose(shown[lit].key);
    }
  };
  // Told by what holds the focus.
  const active = shown[lit] && `${id}-${lit}`;
  const marks = { role: "listbox", "aria-label": label, id, tabIndex: search ? -1 : 0, "aria-activedescendant": search ? undefined : active } as const;

  return (
    <div className="flex min-h-0 flex-1 flex-col" onKeyDown={move}>
      {search && (
        <div className="p-2 pb-1">
          <SearchField role="combobox" aria-expanded aria-controls={id} aria-activedescendant={active} label={search} value={typed} onChange={(text) => (setTyped(text), setLit(0))} />
        </div>
      )}
      <div
        ref={box}
        {...marks}
        onPointerMove={(event) => {
          const over = rowAt(event);
          if (over !== undefined && over !== lit) setLit(over);
        }}
        onClick={(event) => {
          const over = rowAt(event);
          if (over !== undefined && shown[over]) onChoose(shown[over].key);
        }}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-1.5 focus:outline-none"
      >
        {shown.map((option, index) => (
          <Row key={option.key} id={`${id}-${index}`} index={index} option={option} lit={index === lit} chosen={option.key === chosen} />
        ))}
        {shown.length === 0 && <p className="px-3 py-4 text-center text-[13px] text-text-2">Nothing found</p>}
      </div>
      {footer}
    </div>
  );
}

/** The row under the pointer: the list listens for all of its rows, of which there can be a thousand. */
function rowAt(event: React.SyntheticEvent): number | undefined {
  const row = (event.target as HTMLElement).closest<HTMLElement>("[data-row]");
  return row ? Number(row.dataset.row) : undefined;
}

interface RowProps {
  id: string;
  index: number;
  option: PickOption;
  lit: boolean;
  chosen: boolean;
}

const Row = React.memo(function Row({ id, index, option, lit, chosen }: RowProps) {
  return (
    <div
      id={id}
      data-row={index}
      role="option"
      aria-selected={chosen}
      className={cn("flex min-h-10 cursor-pointer items-center gap-3 rounded-[10px] px-2 py-1.5 text-[13px] [contain-intrinsic-size:auto_40px] [content-visibility:auto]", lit && "bg-white/[0.09]")}
    >
      {option.body(lit)}
      {chosen && <Check aria-hidden className="mr-1 size-4 shrink-0 text-brand-300" />}
    </div>
  );
});
