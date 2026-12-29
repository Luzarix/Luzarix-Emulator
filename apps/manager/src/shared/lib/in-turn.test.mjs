// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { inTurn } from "./in-turn.ts";

/** A reading whose answers come when the test says so. */
function reading() {
  const waiting = [];
  const turns = inTurn(() => new Promise((answer) => waiting.push(answer)));
  /** Answers the reading in progress and lets what follows it begin. */
  const answer = async () => {
    waiting.at(-1)();
    await new Promise(setImmediate);
  };
  return { turns, waiting, answer };
}

test("calls during a reading make one more, and all of them end with it", async () => {
  const { turns, waiting, answer } = reading();
  const calls = [turns.run(), turns.run(), turns.run()];
  assert.equal(waiting.length, 1);
  await answer();
  assert.equal(waiting.length, 2);
  await answer();
  await Promise.all(calls);
  assert.equal(waiting.length, 2);
});

test("a change during a reading makes one more, a change without one none", async () => {
  const { turns, waiting, answer } = reading();
  turns.outdated();
  assert.equal(waiting.length, 0);
  const call = turns.run();
  await answer();
  await call;
  assert.equal(waiting.length, 1);
  const next = turns.run();
  turns.outdated();
  await answer();
  await answer();
  await next;
  assert.equal(waiting.length, 3);
});

test("a reading that failed does not end the later ones", async () => {
  let asked = 0;
  const turns = inTurn(async () => {
    asked += 1;
    if (asked === 1) throw new Error("no service");
  });
  await assert.rejects(turns.run());
  await turns.run();
  assert.equal(asked, 2);
});
