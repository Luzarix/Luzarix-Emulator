// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api } from "@/shared/lib/ipc";
import { videoHint } from "./video-hint";

/** Asks a running device what is decoded for it; `id` `null`: nothing is asked. */
export function useVideoHint(id: string | null): string | undefined {
  const [hint, setHint] = React.useState<string>();
  React.useEffect(() => {
    if (!id) return;
    let current = true;
    api
      .deviceVideo(id)
      .then((video) => current && setHint(videoHint(video)))
      .catch(() => undefined);
    return () => {
      current = false;
      setHint(undefined);
    };
  }, [id]);
  return hint;
}
