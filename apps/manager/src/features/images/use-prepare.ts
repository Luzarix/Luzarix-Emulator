// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, events, type CommandError, type PrepareError } from "@/shared/lib/ipc";
import { useToast } from "@/shared/ui/toaster";
import type { Library } from "../devices/use-library";
import { failureText, reduce, type PrepareStates } from "./prepare-state";

/** Preparations under way, this window's and other programs'. Lives with the window, not the page. */
export function usePrepare(library: Library) {
  const { refresh } = library;
  const toast = useToast();
  const [states, dispatch] = React.useReducer(reduce, {} as PrepareStates);

  React.useEffect(() => {
    // `image-updated` follows the last progress on the same connection: it ends a state that a late report revived.
    const unlisten = [
      events.prepareProgress((progress) => dispatch({ type: "progress", progress })),
      events.imageUpdated((image) => dispatch({ type: "ended", image: image.id })),
      events.serviceConnected(() => dispatch({ type: "reset" })),
    ];
    return () => unlisten.forEach((promise) => void promise.then((stop) => stop()));
  }, []);

  const prepare = async (image: string, again: boolean) => {
    dispatch({ type: "started", image });
    try {
      await api.prepareImage(image, again);
      dispatch({ type: "ended", image });
    } catch (cause) {
      const error = cause as PrepareError;
      dispatch({ type: "failed", image, error });
      const text = failureText(error);
      if (text) toast(text, "error");
    } finally {
      void refresh();
    }
  };

  const cancel = async (image: string) => {
    try {
      await api.cancelPrepareImage(image);
    } catch (cause) {
      // None runs any more: what this window shows is over.
      if ((cause as CommandError).kind === "not_found") dispatch({ type: "ended", image });
      else toast(errorMessage(cause), "error");
    }
  };

  const remove = async (image: string) => {
    try {
      await api.deletePreparedImage(image);
    } catch (cause) {
      toast(errorMessage(cause), "error");
    } finally {
      void refresh();
    }
  };

  return { states, prepare, cancel, remove };
}

export type PrepareControl = ReturnType<typeof usePrepare>;
