// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { Rights } from "./access.js";

/** Params of `session.hello`, the first request on every connection. */
export interface HelloParams {
  /**
   * Client name and version (`luzarix-manager/0.2.0`, `luzctl/0.1.0`); the part before `/` is the
   * client's name, recorded as the creator of the devices it creates.
   */
  client: string;
  /**
   * Event names to receive on this connection; empty means none. Device LVMP events come through
   * `device.subscribe`.
   */
  events?: string[];
  /** API versions the client speaks, preferred first (`1.0`). */
  versions: string[];
}

/** Result of `session.hello`. */
export interface HelloResult {
  /** The client's name as the service records it (`luzarix-manager`). */
  client: string;
  /** Events this service can send to it. */
  events: string[];
  /**
   * Methods this client may call: those the service implements, over the network those its token allows. A call outside
   * the list fails with `method_not_found` or `not_permitted`.
   */
  methods: string[];
  /**
   * 1.9: over the network, what the client's token allows (ADR 0044); absent on the computer of the service itself,
   * which has no levels.
   */
  rights?: Rights | null;
  /** Service name and version (`luzd/0.1.0`). */
  server: string;
  /** API version chosen for this connection. */
  version: string;
}
