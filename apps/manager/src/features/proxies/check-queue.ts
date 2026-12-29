// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Checks of many proxies, a few at a time, that can be stopped. No imports: `node --test` runs it as it is. */

/** As many as the service does at once (ADR 0049). */
const AT_ONCE = 8;

export interface CheckProgress {
  /** Waiting for their turn or under way. */
  checking: ReadonlySet<string>;
  done: number;
  total: number;
}

export const NO_CHECKS: CheckProgress = { checking: new Set(), done: 0, total: 0 };

export class CheckQueue {
  private readonly run: (id: string) => Promise<void>;
  private readonly changed: (progress: CheckProgress) => void;
  private readonly limit: number;
  private waiting: string[] = [];
  private readonly under = new Set<string>();
  private done = 0;
  private total = 0;

  /** `run` checks one and never fails: what it meets is its own to tell. */
  constructor(run: (id: string) => Promise<void>, changed: (progress: CheckProgress) => void, limit = AT_ONCE) {
    this.run = run;
    this.changed = changed;
    this.limit = limit;
  }

  /** Those that wait or are under way already are not checked twice. */
  add(ids: readonly string[]): void {
    const fresh = [...new Set(ids)].filter((id) => !this.under.has(id) && !this.waiting.includes(id));
    if (fresh.length === 0) return;
    this.waiting.push(...fresh);
    this.total += fresh.length;
    this.next();
  }

  /** Those under way end by themselves; the others are not begun. */
  stop(): void {
    this.waiting = [];
    this.total = 0;
    this.done = 0;
    this.tell();
  }

  private next(): void {
    while (this.under.size < this.limit && this.waiting.length > 0) {
      const id = this.waiting.shift()!;
      this.under.add(id);
      void this.run(id).finally(() => this.ended(id));
    }
    this.tell();
  }

  private ended(id: string): void {
    this.under.delete(id);
    // After a stop nothing is counted.
    if (this.total > 0) this.done += 1;
    if (this.under.size + this.waiting.length === 0) this.total = this.done = 0;
    this.next();
  }

  private tell(): void {
    this.changed({ checking: new Set([...this.under, ...this.waiting]), done: this.done, total: this.total });
  }
}
