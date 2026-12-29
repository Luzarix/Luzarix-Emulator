// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, events, type StreamInfo } from "@/shared/lib/ipc";
import { useToast } from "@/shared/ui/toaster";

/** Why a stream ended, for a message; a stop the user asked for needs none. */
const ENDED: Record<NonNullable<StreamInfo["reason"]>, string | null> = {
  stopped: null,
  client_gone: "The stream ended: the program that started it closed",
  device_stopped: null,
  server: "The stream server refused the stream or the connection failed",
  error: "The stream failed",
};

/** How often a live stream's frames and latency are read again. */
const REFRESH_MS = 2000;

/** The device's screen stream, if one runs (from this manager or any other program), live from the service. */
export function useStream(device: string) {
  const [stream, setStream] = React.useState<StreamInfo | null>(null);
  const toast = useToast();

  React.useEffect(() => {
    api
      .streams()
      .then((list) => setStream(list.find((item) => item.device === device && item.state !== "ended") ?? null))
      .catch(() => setStream(null));
    const unlisten = events.streamState((info) => {
      if (info.device !== device) return;
      if (info.state !== "ended") {
        setStream(info);
        return;
      }
      setStream((current) => (current && current.id !== info.id ? current : null));
      const message = info.reason ? ENDED[info.reason] : null;
      if (message) toast(info.error ? `${message}: ${info.error}` : message, "error");
    });
    return () => void unlisten.then((stop) => stop());
  }, [device, toast]);

  // Frames and latency change without a state change: read them again while the stream lives.
  const live = stream?.id;
  React.useEffect(() => {
    if (!live) return;
    const timer = window.setInterval(() => {
      api
        .streams()
        .then((list) => {
          const found = list.find((item) => item.id === live);
          if (found && found.state !== "ended") setStream(found);
        })
        .catch(() => undefined);
    }, REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [live]);

  return stream;
}
