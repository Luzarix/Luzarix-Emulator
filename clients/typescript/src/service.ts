// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Starting `luzd` when it does not run.

import { spawn } from "node:child_process";
import { statSync } from "node:fs";
import { delimiter, join } from "node:path";

import { ApiError } from "./errors.js";

function isFile(path: string): boolean {
  try {
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

function onPath(): string | undefined {
  const name = process.platform === "win32" ? "luzd.exe" : "luzd";
  const folders = (process.env["PATH"] ?? "").split(delimiter).filter(Boolean);
  return folders.map((folder) => join(folder, name)).find(isFile);
}

/** Starts `luzd` detached: the given path, else `LUZD_EXE`, else `luzd` on the `PATH`. */
export function startService(luzd?: string): Promise<void> {
  const program = luzd ?? (process.env["LUZD_EXE"] || onPath());
  if (!program || !isFile(program)) {
    return Promise.reject(new ApiError("transport", "the emulator service luzd is not installed (LUZD_EXE)",
      { retryable: false }));
  }
  return new Promise((resolve, reject) => {
    const failed = (cause: unknown) =>
      reject(new ApiError("transport", `could not start ${program}: ${(cause as Error).message}`, { cause }));
    try {
      // No handle of this process goes along: a pipe of the caller must not live as long as the service.
      // `--background`: the service leaves this program's process tree, so its end does not take the devices along.
      const child = spawn(program, ["--background"], { detached: true, stdio: "ignore", windowsHide: true });
      child.once("error", failed);
      child.once("spawn", () => {
        child.unref();
        resolve();
      });
    } catch (error) {
      failed(error);
    }
  });
}
