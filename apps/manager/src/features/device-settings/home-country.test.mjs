// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { test } from "node:test";
import { homeCountry } from "./home-country.ts";

const offered = ["AF", "DE", "UA", "US"].map((code) => ({ code }));

test("a new SIM is of the country of this computer", () => {
  assert.equal(homeCountry(["uk-UA", "en-US"], offered), "UA");
  assert.equal(homeCountry(["de"], offered), "DE");
  assert.equal(homeCountry(["de-DE"], []), "DE");
});

test("a country without operators and an unknown language are passed over", () => {
  assert.equal(homeCountry(["la-VA", "de-AT", "uk"], offered), "UA");
  assert.equal(homeCountry(["not a language", ""], offered), "US");
  assert.equal(homeCountry([], offered), "US");
});
