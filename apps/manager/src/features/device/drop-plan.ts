// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/**
 * What dropping files on a device means: APKs are installed (the splits of one app together), everything else is copied
 * into Download. No imports, so that `node --test` runs it.
 */

export type Job =
  | { kind: "install"; name: string; files: string[] }
  | { kind: "copy"; name: string; files: [string] }
  | { kind: "refuse"; name: string; reason: string };

/** Archives of an app's APKs, which are not read yet. */
const ARCHIVES = [".apks", ".xapk", ".apkm"];
export const ARCHIVE_REFUSAL = ".apks, .xapk and .apkm archives are not supported yet.";

export function baseName(path: string): string {
  return path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1) || path;
}

function folderOf(path: string): string {
  return path.slice(0, path.length - baseName(path).length).toLowerCase();
}

const isApk = (path: string) => path.toLowerCase().endsWith(".apk");
const isSplit = (path: string) => /^split_.+\.apk$/i.test(baseName(path));

/** The jobs of a drop, apps first, in the order the files came. */
export function plan(paths: string[]): Job[] {
  const apks = paths.filter(isApk);
  const bases = new Set(apks.filter((path) => baseName(path).toLowerCase() === "base.apk").map(folderOf));
  // A split belongs to the `base.apk` of its own folder; without one it is an app of its own.
  const grouped = (path: string) => isSplit(path) && bases.has(folderOf(path));
  const installs: Job[] = apks
    .filter((path) => !grouped(path))
    .map((path) => {
      const splits = baseName(path).toLowerCase() === "base.apk" ? apks.filter((other) => grouped(other) && folderOf(other) === folderOf(path)) : [];
      return { kind: "install", name: baseName(path), files: [path, ...splits] };
    });
  const rest: Job[] = paths
    .filter((path) => !isApk(path))
    .map((path) => {
      const name = baseName(path);
      return ARCHIVES.some((end) => name.toLowerCase().endsWith(end))
        ? { kind: "refuse", name, reason: ARCHIVE_REFUSAL }
        : { kind: "copy", name, files: [path] };
    });
  return [...installs, ...rest];
}

/** What the frame says while files hang over the window. */
export function hoverLabel(paths: string[]): string {
  const jobs = plan(paths);
  const installs = jobs.filter((job) => job.kind === "install").length;
  const copies = jobs.filter((job) => job.kind === "copy").length;
  if (installs && copies) return "Install and copy to Download";
  if (installs) return installs === 1 ? "Install app" : `Install ${installs} apps`;
  if (copies) return "Copy to Download";
  return ARCHIVE_REFUSAL;
}
