// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { hypervisorProblem, problemText, warnedProblems } from "./readiness.ts";

const problems = ["runtime_program", "runtime_pack", "images_folder"].map((id) => ({ id, message: "luzvm" }));
const ids = (plan, pending) => warnedProblems(problems, plan, pending).map((problem) => problem.id);

test("what the first run offers is not warned about too", () => {
  assert.deepEqual(ids({ needs_runtime: true, needs_image: true }, false), ["runtime_program"]);
  assert.deepEqual(ids({ needs_runtime: false, needs_image: true }, false), ["runtime_program", "runtime_pack"]);
  assert.deepEqual(ids(null, true), ["runtime_program"]);
  assert.equal(ids(null, false).length, 3);
});

test("known problems are told in the manager's words, others as the service says", () => {
  for (const problem of problems) assert.ok(!problemText(problem).includes("luzvm"));
  assert.equal(problemText({ id: "other", message: "as is" }), "as is");
});

test("what the hypervisor card tells is not warned about too", () => {
  for (const id of ["virtualization_off", "hypervisor_feature", "hypervisor_idle"]) {
    const found = [{ id, message: "as the service says" }, ...problems];
    assert.equal(hypervisorProblem(found), id);
    assert.equal(warnedProblems(found, null, false).length, 3);
    assert.notEqual(problemText(found[0]), "as the service says");
  }
  assert.equal(hypervisorProblem(problems), null);
});
