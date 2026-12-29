// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { Generation } from "./config.js";

/** One country and the public networks a device without a named operator gets one of. */
export interface OperatorCountry {
  /** ISO 3166 alpha-2: `luz-config` `network.country`. */
  country: string;
  name: string;
  operators: OperatorInfo[];
}

/** One operator. */
export interface OperatorInfo {
  /** The name the device shows. */
  name: string;
  /** MCC + MNC (`26201`): `luz-config` `network.operator`. */
  numeric: string;
  /** What the network runs, oldest first: `luz-config` `network.generation`. */
  technologies: Generation[];
}

/** Result of `network.operators`: countries by name. */
export interface OperatorList {
  countries: OperatorCountry[];
}

/** Params of `network.operators`. */
export interface OperatorParams {
  /** Only this country (ISO 3166 alpha-2, `DE`); absent: every country of the catalog. */
  country?: string | null;
}
