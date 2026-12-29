// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The session over a connected transport: `session.hello` and what every client offers. No Node modules.

import type { AnyEventListener, CallOptions } from "./connection.js";
import { Downloads } from "./downloads.js";
import { ApiError } from "./errors.js";
import { API_VERSIONS, type Events, type HelloResult, type Methods, type Rights } from "./generated/index.js";
import type { Transport } from "./link.js";

export interface SessionOptions {
  /** `name/version`; the service records the name as the creator of the devices. */
  client: string;
  /** The events this connection receives. */
  events?: (keyof Events)[];
  /** Listens from the first message on, before `connect` resolves. */
  onEvent?: AnyEventListener;
}

export class ApiClient extends Downloads {
  #hello: HelloResult | undefined;

  /** Result of `session.hello`: the version, the service and what it implements. */
  get hello(): HelloResult {
    if (!this.#hello) throw new ApiError("invalid_request", "the session is not open", { retryable: false });
    return this.#hello;
  }

  /** What the token of a network connection allows; `undefined` over the pipe. */
  get rights(): Rights | undefined {
    return this.hello.rights ?? undefined;
  }

  /** Whether the service has `method` and lets this client call it. */
  may(method: keyof Methods): boolean {
    return this.hello.methods.includes(method);
  }

  /** Opens the session over a transport that is already connected. */
  static async open<T extends ApiClient>(this: new (transport: Transport) => T, transport: Transport,
    options: SessionOptions): Promise<T> {
    const client = new this(transport);
    if (options.onEvent) client.onEvent(options.onEvent);
    try {
      const hello = await client.call("session.hello",
        { client: options.client, versions: [...API_VERSIONS], events: options.events ?? [] });
      if (!API_VERSIONS.includes(hello.version)) throw incompatible(hello.version);
      (client as ApiClient).#hello = hello;
      return client;
    } catch (error) {
      client.close();
      if (error instanceof ApiError && error.kind === "incompatible" && error.code !== undefined) {
        throw incompatible(undefined, error);
      }
      throw error;
    }
  }

  /**
   * One LVMP method of a running device (`docs/lvmp.md`): its params and result are those of
   * `docs/lvmp.schema.json`. LVMP errors come back with their kinds.
   */
  deviceCall<R = unknown>(device: string, method: string, params?: unknown, options?: CallOptions): Promise<R> {
    const call = params === undefined ? { device, method } : { device, method, params };
    return this.call("device.call", call, options) as Promise<R>;
  }
}

function incompatible(version: string | undefined, error?: ApiError): ApiError {
  const spoken = `${API_VERSIONS[0]} to ${API_VERSIONS.at(-1)}`;
  const theirs = version === undefined ? "none of the versions" : `version ${version}, not one of those`;
  return new ApiError("incompatible",
    `the emulator service speaks ${theirs} of lea/1 that this client does (${spoken}); update the older of the two`,
    { retryable: false, ...(error?.code === undefined ? {} : { code: error.code }),
      ...(error?.data === undefined ? {} : { data: error.data }) });
}
