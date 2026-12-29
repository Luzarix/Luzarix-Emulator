// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { Image } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { madeOfText } from "./own-system";

/** What a made image is made of, and what the service says is missing in it. */
export function MadeOf({ image }: { image: Image }) {
  const made = image.made_of;
  if (!made) return null;
  return (
    <div className="mt-0.5">
      <p className="break-words">{madeOfText(made)}</p>
      {(made.notes ?? []).length > 0 && (
        <ul className="mt-0.5 list-disc pl-4">
          {made.notes?.map((note) => (
            <li key={note}>{plain(note)}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
