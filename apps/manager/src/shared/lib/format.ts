// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Human sizes and durations for the interface. */

export function bytes(value: number): string {
  if (value >= 1024 ** 3) return `${(value / 1024 ** 3).toFixed(1)} GB`;
  if (value >= 1024 ** 2) return `${Math.round(value / 1024 ** 2)} MB`;
  return `${Math.round(value / 1024)} KB`;
}

export function memory(mib: number): string {
  return mib % 1024 === 0 ? `${mib / 1024} GB` : `${(mib / 1024).toFixed(1)} GB`;
}

export function seconds(ms: number): string {
  return `${(ms / 1000).toFixed(1)} s`;
}

export function capitalized(text: string): string {
  return text ? text[0].toUpperCase() + text.slice(1) : text;
}

export function date(ms: number): string {
  return new Date(ms).toLocaleDateString("en", { day: "numeric", month: "short", year: "numeric" });
}
