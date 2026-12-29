// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The TLS connection of Node, checked before anything but the handshake leaves this computer.

import { X509Certificate, createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { isIP } from "node:net";
import { checkServerIdentity, connect, type ConnectionOptions, type TLSSocket } from "node:tls";

import { ApiError } from "../errors.js";
import type { Target } from "./address.js";

/** Trust exactly this certificate (file or PEM, name `luzarix-emulator`), or the one with this SHA-256 (DER). */
export type NodeCertificate = { file: string } | { pem: string } | { sha256: string };

/** The name in the certificate the service makes for itself. */
const OWN_NAME = "luzarix-emulator";

const digest = (der: Buffer) => createHash("sha256").update(der).digest("hex");

function untrusted(message: string, cause?: unknown): ApiError {
  return new ApiError("untrusted", `${message}; nothing was sent. Compare with the certificate SHA-256 that the Manager `
    + "or `luzctl access list` shows", { retryable: false, cause });
}

interface Pin {
  options: ConnectionOptions;
  /** The SHA-256 the server's certificate must have. */
  sha256?: string;
}

function readPem(certificate: { file: string } | { pem: string }): string {
  if ("pem" in certificate) return certificate.pem;
  try {
    return readFileSync(certificate.file, "utf8");
  } catch (error) {
    throw new ApiError("invalid_request", `cannot read the certificate file: ${(error as Error).message}`,
      { retryable: false, cause: error });
  }
}

function pinOf(target: Target, certificate: NodeCertificate | undefined): Pin {
  if (!certificate) return { options: isIP(target.host) ? {} : { servername: target.host } };
  if ("sha256" in certificate) {
    const sha256 = certificate.sha256.replaceAll(":", "").toLowerCase();
    if (!/^[0-9a-f]{64}$/.test(sha256)) {
      throw new ApiError("invalid_request", "certificate.sha256 is 64 hex digits", { retryable: false });
    }
    // The pin takes the place of the authorities: it is compared below, before a byte of HTTP.
    return { options: { rejectUnauthorized: false }, sha256 };
  }
  const pem = readPem(certificate);
  let expected: X509Certificate;
  try {
    expected = new X509Certificate(pem);
  } catch (error) {
    throw new ApiError("invalid_request", "the certificate is not a PEM certificate", { retryable: false,
      cause: error });
  }
  return {
    options: { ca: [pem], servername: OWN_NAME,
      checkServerIdentity: (_host, peer) => checkServerIdentity(OWN_NAME, peer) },
    sha256: digest(expected.raw),
  };
}

/** A connected TLS socket whose certificate was accepted. */
export function connectTls(target: Target, certificate: NodeCertificate | undefined,
  timeoutMs: number): Promise<TLSSocket> {
  const pin = pinOf(target, certificate);
  return new Promise((resolve, reject) => {
    const socket = connect({ host: target.host, port: target.port, minVersion: "TLSv1.3", ...pin.options });
    const failed = (error: NodeJS.ErrnoException) => {
      clearTimeout(timer);
      socket.destroy();
      const code = error.code ?? "";
      if (/CERT|SELF_SIGNED|ALTNAME|UNABLE_TO/.test(code)) {
        reject(untrusted(`the certificate of the service is not trusted (${code})`, error));
      } else {
        reject(new ApiError("transport", `cannot connect: ${error.message}. Check that network access is on and `
          + "the firewall allows the port", { cause: error }));
      }
    };
    const timer = setTimeout(() => failed(Object.assign(new Error(`no answer in ${timeoutMs} ms`), {})), timeoutMs);
    socket.once("error", failed);
    socket.once("secureConnect", () => {
      clearTimeout(timer);
      const peer = socket.getPeerX509Certificate();
      if (pin.sha256 && (!peer || digest(peer.raw) !== pin.sha256)) {
        socket.destroy();
        return reject(untrusted("the service has another certificate than the one given"));
      }
      socket.off("error", failed);
      // The WebSocket takes the socket over; an error until then must not end the process.
      socket.on("error", () => {});
      resolve(socket);
    });
  });
}
