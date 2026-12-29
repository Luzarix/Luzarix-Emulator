// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Where the user's service listens.

import { execFile } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";

import { ApiError } from "./errors.js";

/** The user's security identifier, as `whoami` reports it. */
function userSid(): Promise<string> {
  const program = join(process.env["SystemRoot"] ?? "", "System32", "whoami.exe");
  return new Promise((resolve, reject) => {
    execFile(program, ["/user", "/fo", "csv", "/nh"], { windowsHide: true }, (error, stdout) => {
      const sid = /"(S-1-[0-9-]+)"\s*$/.exec(stdout ?? "")?.[1];
      if (sid) resolve(sid);
      else reject(new ApiError("transport", "cannot read the user's security identifier", { cause: error }));
    });
  });
}

/** `LUZD_ENDPOINT`, else the named pipe of this user (Windows) or the socket in the data folder (macOS). */
export async function defaultEndpoint(): Promise<string> {
  const given = process.env["LUZD_ENDPOINT"];
  if (given) return given;
  if (process.platform === "win32") return `\\\\.\\pipe\\luzarix-emulator-${await userSid()}`;
  if (process.platform === "darwin") {
    return join(homedir(), "Library", "Application Support", "Luzarix Emulator", "luzd.sock");
  }
  throw new ApiError("transport", "the emulator service has no endpoint on this system (LUZD_ENDPOINT)",
    { retryable: false });
}
