// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Downloads of `lea/1` 1.8 (`docs/api.md`, "Downloads"). A pull belongs to the connection that asked for it: keep
// the client open while it runs.

import { Connection, type CallOptions } from "./connection.js";
import type { Catalog, ImageInfo, PullProgress, RuntimeInfo, RuntimeList } from "./generated/index.js";

export interface PullOptions extends CallOptions {
  /** Gets every `pull.progress` of this pull; needs `"pull.progress"` among the events of `connect`. */
  onProgress?: (progress: PullProgress) => void;
}

export class Downloads extends Connection {
  /** The newest release's catalog; `refresh` reads it from the source again. */
  catalogList(refresh = false): Promise<Catalog> {
    return this.call("catalog.list", refresh ? { refresh: true } : {});
  }

  /** Installed runtime packs and the one devices start with. */
  runtimeList(): Promise<RuntimeList> {
    return this.call("runtime.list");
  }

  /** Downloads and installs the runtime pack (the newest without `version`); resolves once installed. */
  runtimePull(version?: string, options: PullOptions = {}): Promise<RuntimeInfo> {
    const params = version === undefined ? {} : { version };
    return this.#watched(options, (progress) => progress.kind === "runtime",
      () => this.call("runtime.pull", params, options));
  }

  /** Downloads and installs a catalog image; resolves once installed. */
  imagePull(image: string, version?: string, options: PullOptions = {}): Promise<ImageInfo> {
    const params = version === undefined ? { image } : { image, version };
    return this.#watched(options,
      (progress) => progress.kind === "image" && progress.item.startsWith(`${image}@`),
      () => this.call("images.pull", params, options));
  }

  /** Ends the running pull of `item` (`<id>@<version>`, as `pull.progress` names it). */
  async pullCancel(item: string): Promise<void> {
    await this.call("pull.cancel", { item });
  }

  async #watched<T>(options: PullOptions, mine: (progress: PullProgress) => boolean,
    pull: () => Promise<T>): Promise<T> {
    const report = options.onProgress;
    const stop = report && this.on("pull.progress", (progress) => {
      if (mine(progress)) report(progress);
    });
    try {
      return await pull();
    } finally {
      stop?.();
    }
  }
}
