// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// What both network transports check before they connect, and how their failures read. No Node modules.
// No message here names the token or repeats the address as it was given (a token may have been put into it).

import { ApiError } from "../errors.js";

export interface Target {
  url: string;
  host: string;
  port: number;
  tls: boolean;
}

function refuse(message: string): ApiError {
  return new ApiError("invalid_request", message, { retryable: false });
}

export function isLoopback(host: string): boolean {
  return host === "localhost" || host === "::1" || /^127(\.\d{1,3}){3}$/.test(host);
}

/** `host:port` (TLS), `wss://…`, or `ws://…` for a loopback address. */
export function parseAddress(address: string): Target {
  const full = address.includes("://");
  if (!full && !/:\d+$/.test(address)) throw refuse("give the address as host:port, as the service shows it");
  let url: URL;
  try {
    url = new URL(full ? address : `wss://${address}`);
  } catch {
    throw refuse("the address cannot be read; give host:port or wss://host:port");
  }
  if (url.protocol !== "wss:" && url.protocol !== "ws:") throw refuse("the address must start with wss:// or ws://");
  const extra = url.username || url.password || /[?#]/.test(address);
  if (extra || !["/", "/lea/1"].includes(url.pathname)) {
    throw refuse("the address takes a host and a port only; the token goes into the `token` option");
  }
  const host = url.hostname.replace(/^\[|\]$/g, "");
  const tls = url.protocol === "wss:";
  if (!tls && !isLoopback(host)) {
    throw refuse("ws:// sends the token unprotected and is for this computer only; use wss://");
  }
  return { url: `${url.protocol}//${url.host}/lea/1`, host, port: Number(url.port || (tls ? 443 : 80)), tls };
}

/** A token is a word of the subprotocol's alphabet: a wrong one must not end up in an error of the platform. */
export function checkToken(token: string): string {
  if (typeof token !== "string" || !/^[A-Za-z0-9._-]{1,200}$/.test(token)) {
    throw refuse("the token is not one: it looks like luz_ followed by 64 hex digits");
  }
  return token;
}

/** The answer of the service when it does not accept the WebSocket. */
export function statusError(status: number): ApiError {
  const fail = (kind: "unauthorized" | "forbidden" | "transport", message: string) =>
    new ApiError(kind, message, { retryable: false, code: status });
  if (status === 401) {
    return fail("unauthorized", "the service did not accept the token (401); add a new one in the Manager "
      + "(Settings, Access from other computers) or with `luzctl access add`");
  }
  if (status === 403) {
    return fail("forbidden", "the service refused this page or host name (403); add the page to the allowed web pages, "
      + "or the computer's name to network.hosts, or connect by its IP address");
  }
  if (status === 404) return fail("transport", "there is no lea/1 at this address (404); check address and port");
  return fail("transport", `the service refused the connection (status ${status})`);
}

/** Why a session ended, by its WebSocket close code. */
export function closeError(code: number): ApiError {
  const why = code === 1008 ? "the service waited too long for session.hello (1008)"
    : code === 1009 ? "a message was longer than 4 MiB (1009)"
    : code === 1002 ? "the service saw a protocol error (1002); update the older of client and service"
    : "the connection was lost, its token was removed or network access was switched off; connect again";
  return new ApiError("transport", `the connection ended: ${why}`, { retryable: code !== 1002 && code !== 1009 });
}
