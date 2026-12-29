// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Calls and events over a transport: requests matched by `id`, notifications handed to the listeners.

import { ApiError } from "./errors.js";
import { METHODS_WITH_PARAMS, type ErrorObject, type Events, type Methods } from "./generated/index.js";
import type { Transport } from "./link.js";

export const CALL_TIMEOUT_MS = 120_000;
export const LONG_CALL_TIMEOUT_MS = 1_200_000;

/** Methods that take as long as their download or their boot takes: no timeout unless the caller sets one. */
const UNTIMED: ReadonlySet<string> = new Set(["runtime.pull", "images.pull", "images.prepare"]);
/** Methods that copy a device's disk or memory, unpack a package, boot an image or record a trace: minutes on a slow disk.
 *  Checks of proxies wait for one another, and a rotation for the provider. */
const LONG: ReadonlySet<string> = new Set(["devices.create", "devices.clone", "host.check", "images.import",
  "layers.add", "layers.refresh", "devices.diagnose", "devices.suspend",
  "snapshots.save", "snapshots.load", "proxies.check", "proxies.rotate"]);

/** How long a call of `method` waits when the caller does not say; `null`: until it is answered. */
export function defaultTimeoutMs(method: string): number | null {
  if (UNTIMED.has(method)) return null;
  return LONG.has(method) ? LONG_CALL_TIMEOUT_MS : CALL_TIMEOUT_MS;
}

export interface CallOptions {
  /** A retry with the same id is answered once. Generated when absent. */
  requestId?: string;
  /** `null` waits for the answer however long it takes. */
  timeoutMs?: number | null;
}

/** The arguments of `call` after the method: params may be left out where none of their members is required. */
export type CallArgs<M extends keyof Methods> = Methods[M]["params"] extends undefined
  ? [params?: undefined, options?: CallOptions]
  : Record<never, never> extends Methods[M]["params"]
    ? [params?: Methods[M]["params"], options?: CallOptions]
    : [params: Methods[M]["params"], options?: CallOptions];

export type EventListener<E extends keyof Events> = (payload: Events[E]) => void;
export type AnyEventListener = <E extends keyof Events>(name: E, payload: Events[E]) => void;

interface Pending {
  resolve(result: unknown): void;
  reject(error: ApiError): void;
  timer: ReturnType<typeof setTimeout> | undefined;
}

interface Message {
  id?: number | string | null;
  method?: keyof Events;
  params?: never;
  result?: unknown;
  error?: ErrorObject;
}

/** Eight random bytes: request ids of two clients do not meet. */
function randomTag(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(8));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export class Connection {
  readonly #transport: Transport;
  readonly #pending = new Map<number, Pending>();
  readonly #listeners = new Set<AnyEventListener>();
  /** The waits for an event that the end of the connection rejects. */
  readonly #waits = new Set<() => void>();
  readonly #tag = `ts-${randomTag()}`;
  #nextId = 1;
  #isClosed = false;
  /** Why the connection ended, when the transport knows it. */
  #reason: ApiError | undefined;
  /** Resolves when the connection ends, from either side. */
  readonly closed: Promise<void>;

  constructor(transport: Transport) {
    this.#transport = transport;
    this.closed = new Promise((resolve) => transport.onClose((reason) => {
      this.#reason = reason;
      this.#end();
      resolve();
    }));
    transport.onMessage((message) => this.#receive(message));
  }

  /** Calls `method` and resolves with its result; rejects with `ApiError`. */
  call<M extends keyof Methods>(method: M, ...args: CallArgs<M>): Promise<Methods[M]["result"]> {
    const [given, options = {}] = args as [unknown?, CallOptions?];
    const params = given ?? (METHODS_WITH_PARAMS.has(method) ? {} : undefined);
    const id = this.#nextId++;
    const timeoutMs = options.timeoutMs === undefined
      ? defaultTimeoutMs(method)
      : options.timeoutMs;
    return new Promise((resolve, reject) => {
      if (this.#isClosed) return reject(this.#ended());
      const timer = timeoutMs === null ? undefined : setTimeout(() => {
        this.#pending.delete(id);
        reject(new ApiError("timeout", `${method}: no answer in ${timeoutMs} ms`));
      }, timeoutMs);
      this.#pending.set(id, { resolve: resolve as (result: unknown) => void, reject, timer });
      const request = { jsonrpc: "2.0", id, request_id: options.requestId ?? `${this.#tag}-${id}`, method, params };
      try {
        this.#transport.send(JSON.stringify(request));
      } catch (error) {
        this.#take(id);
        reject(error);
      }
    });
  }

  /** Listens to every event; returns what ends it. */
  onEvent(listener: AnyEventListener): () => void {
    this.#listeners.add(listener);
    return () => void this.#listeners.delete(listener);
  }

  /** Listens to one event of those listed at `connect`; returns what ends it. */
  on<E extends keyof Events>(name: E, listener: EventListener<E>): () => void {
    return this.onEvent((event, payload) => {
      if ((event as string) === name) listener(payload as unknown as Events[E]);
    });
  }

  /** The next `name` event that `matches`; rejects after `timeoutMs` or when the connection ends. */
  waitFor<E extends keyof Events>(name: E, matches: (payload: Events[E]) => boolean = () => true,
    timeoutMs: number | null = CALL_TIMEOUT_MS): Promise<Events[E]> {
    return new Promise((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const ended = () => finish(() => reject(this.#ended()));
      const finish = (settle: () => void) => {
        this.#waits.delete(ended);
        clearTimeout(timer);
        stop();
        settle();
      };
      const stop = this.on(name, (payload) => {
        if (matches(payload)) finish(() => resolve(payload));
      });
      if (timeoutMs !== null) {
        timer = setTimeout(() => finish(() => reject(new ApiError("timeout", `no ${name} in ${timeoutMs} ms`))),
          timeoutMs);
      }
      if (this.#isClosed) ended();
      else this.#waits.add(ended);
    });
  }

  close(): void {
    this.#transport.close();
  }

  #take(id: number): Pending | undefined {
    const pending = this.#pending.get(id);
    this.#pending.delete(id);
    clearTimeout(pending?.timer);
    return pending;
  }

  #receive(text: string): void {
    let message: Message;
    try {
      message = JSON.parse(text) as Message;
    } catch {
      return;
    }
    if (typeof message?.id === "number") {
      const pending = this.#take(message.id);
      if (message.error) pending?.reject(ApiError.from(message.error));
      else pending?.resolve(message.result);
    } else if (message?.method) {
      for (const listener of [...this.#listeners]) {
        try {
          listener(message.method, (message.params ?? {}) as never);
        } catch (error) {
          // A caller's listener must not end the connection.
          console.warn(`event listener of ${message.method} failed: ${String(error)}`);
        }
      }
    }
  }

  #ended(): ApiError {
    return this.#reason ?? new ApiError("transport", "the connection ended");
  }

  #end(): void {
    this.#isClosed = true;
    for (const id of [...this.#pending.keys()]) {
      this.#take(id)?.reject(this.#ended());
    }
    for (const ended of [...this.#waits]) ended();
  }
}
