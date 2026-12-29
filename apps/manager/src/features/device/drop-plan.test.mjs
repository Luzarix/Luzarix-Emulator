// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { hoverLabel, plan } from "./drop-plan.ts";
import { inWords } from "./transfer-reasons.ts";

test("each APK is an app and other files go to Download", () => {
  const jobs = plan(["C:\\d\\a.apk", "C:\\d\\photo.jpg", "C:\\d\\B.APK", "C:\\d\\pack.xapk"]);
  assert.deepEqual(
    jobs.map((job) => [job.kind, job.name]),
    [["install", "a.apk"], ["install", "B.APK"], ["copy", "photo.jpg"], ["refuse", "pack.xapk"]],
  );
});

test("splits join the base of their own folder", () => {
  const jobs = plan(["C:\\a\\split_config.x86_64.apk", "C:\\a\\base.apk", "C:\\a\\split_en.apk", "C:\\b\\split_en.apk", "C:\\a\\other.apk"]);
  assert.deepEqual(jobs[0].files, ["C:\\a\\base.apk", "C:\\a\\split_config.x86_64.apk", "C:\\a\\split_en.apk"]);
  assert.deepEqual(jobs.map((job) => job.name), ["base.apk", "split_en.apk", "other.apk"]);
});

test("splits without a base are apps of their own", () => {
  assert.equal(plan(["/x/split_a.apk", "/x/split_b.apk"]).length, 2);
});

test("the frame says what a drop will do", () => {
  assert.equal(hoverLabel(["a.apk"]), "Install app");
  assert.equal(hoverLabel(["a.apk", "b.apk"]), "Install 2 apps");
  assert.equal(hoverLabel(["a.txt"]), "Copy to Download");
  assert.equal(hoverLabel(["a.txt", "b.apk"]), "Install and copy to Download");
  assert.match(hoverLabel(["a.apks"]), /not supported/);
});

test("the common failures are said in words", () => {
  const android = (message) => inWords({ message, reason: "vm_state", detail: "refused" });
  assert.match(android("INSTALL_FAILED_NO_MATCHING_ABIS: x"), /processor type/);
  assert.match(android("INSTALL_FAILED_VERSION_DOWNGRADE"), /newer version/);
  assert.match(android("INSTALL_FAILED_UPDATE_INCOMPATIBLE: signatures"), /another key/);
  assert.match(android("INSTALL_FAILED_INSUFFICIENT_STORAGE"), /space/);
  assert.match(android("INSTALL_PARSE_FAILED_NOT_APK: x"), /broken/);
  assert.equal(android("INSTALL_FAILED_X"), "Android refused the app: INSTALL_FAILED_X");
  assert.match(inWords({ message: "m", reason: "resource" }), /space/);
  assert.match(inWords({ message: "m", reason: "not_supported", detail: "old_image" }), /too old/);
  assert.equal(inWords({ message: "other", reason: "internal_error" }), "other");
});
