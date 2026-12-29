// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Check, FolderOpen, TriangleAlert, Trash2 } from "lucide-react";
import { api, errorMessage, type Image } from "@/shared/lib/ipc";
import { bytes } from "@/shared/lib/format";
import { plain } from "@/shared/lib/words";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { CardLight } from "@/shared/ui/hue";
import { useToast } from "@/shared/ui/toaster";
import { PhoneFrame } from "../devices/device-phone";
import { wallpaperPreview } from "../devices/wallpapers";
import { MadeOf } from "./made-of";
import { googleText } from "./own-system";
import { PreparedRow } from "./prepared-row";
import type { PrepareControl } from "./use-prepare";

interface ImageCardProps {
  image: Image;
  newest: boolean;
  canPrepare: boolean;
  prepare: PrepareControl;
}

/** An installed image: which Android it is, how it came here and what can be done with it. */
export function ImageCard({ image, newest, canPrepare, prepare }: ImageCardProps) {
  return (
    <li className="group/lit lx-panel relative flex animate-rise flex-col overflow-hidden rounded-[22px]">
      <CardLight className="-top-32 -left-24 size-80" />
      <div className="relative flex items-center gap-5 p-5">
        <Looks variants={image.wallpapers ?? []} />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-[18px] leading-7 font-semibold tracking-[-0.02em]">Android {image.android}</h2>
            <Badge>API {image.api_level}</Badge>
            <Badge>{image.arch}</Badge>
            {newest && <Badge hue="brand">Newest</Badge>}
          </div>
          <CheckLine image={image} />
          <p className="mt-1 text-[13px] leading-snug text-text-2 tabular-nums">{[`Version ${image.version}`, bytes(image.size_bytes), googleText(image.variant)].filter(Boolean).join(" · ")}</p>
          <div className="mt-1.5 text-[12px] leading-snug text-text-3">
            {image.id !== image.version && <p className="break-all">{image.id}</p>}
            <MadeOf image={image} />
          </div>
        </div>
        <CardActions image={image} preparing={image.id in prepare.states} />
      </div>
      <PreparedRow image={image} supported={canPrepare} control={prepare} />
    </li>
  );
}

function CardActions({ image, preparing }: { image: Image; preparing: boolean }) {
  const toast = useToast();
  const kept = preparing ? "It is being prepared" : image.devices > 0 ? "Devices use it" : null;
  return (
    <div className="flex shrink-0 items-center gap-1 self-start">
      <Button size="icon-sm" variant="ghost" aria-label="Open folder" title="Open folder" onClick={() => api.openFolder(image.path)}>
        <FolderOpen />
      </Button>
      {image.source === "imported" && (
        <span title={kept ?? "Delete the imported image"}>
          <Button size="icon-sm" variant="ghost" aria-label="Delete image" disabled={kept !== null} onClick={() => api.deleteImage(image.id).catch((cause) => toast(errorMessage(cause), "error"))}>
            <Trash2 />
          </Button>
        </span>
      )}
    </div>
  );
}

/** How many of the image's wallpapers are shown. */
const SHOWN = 3;

/** The looks a device of this image can have, as a fan of phones. */
function Looks({ variants }: { variants: string[] }) {
  const shown = variants.slice(0, SHOWN);
  return (
    <span aria-hidden className="flex w-[118px] shrink-0 items-center justify-center">
      {shown.length === 0 ? (
        <PhoneFrame width={1080} height={2160} box={[44, 88]}>
          <span className="absolute inset-0 bg-[radial-gradient(120%_70%_at_20%_0%,#2e5bf0,#12266e_46%,var(--lx-abyss))]" />
        </PhoneFrame>
      ) : (
        shown.map((variant, index) => (
          <PhoneFrame key={variant} width={1080} height={2160} box={[44, 88]} className={index > 0 ? "-ml-2 shadow-[-6px_0_14px_-4px_rgba(3,6,20,.9)]" : ""}>
            <img src={wallpaperPreview(variant)} alt="" title={variant} draggable={false} className="size-full object-cover" />
          </PhoneFrame>
        ))
      )}
    </span>
  );
}

/** What the test boot of an imported image showed: whether devices can be made of it. */
function CheckLine({ image }: { image: Image }) {
  const check = image.check;
  if (image.source !== "imported") return null;
  if (!check) return <Badge className="mt-1.5">Imported · not test-booted</Badge>;
  if (check.boots) {
    return (
      <Badge hue="success" className="mt-1.5">
        <Check /> Boots in {Math.round((check.boot_ms ?? 0) / 1000)} s
      </Badge>
    );
  }
  return (
    <p className="mt-1.5 flex items-start gap-1.5 text-[13px] leading-snug break-words text-danger-text">
      <TriangleAlert aria-hidden className="mt-0.5 size-3.5 shrink-0" />
      <span className="min-w-0">
        <span className="font-medium">Did not boot</span>
        {check.stage ? ` (stopped at ${check.stage})` : ""}: {plain(check.error ?? "")}
      </span>
    </p>
  );
}
