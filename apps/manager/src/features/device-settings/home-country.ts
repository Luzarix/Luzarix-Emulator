// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

const ELSEWHERE = "US";

/** The country a new SIM is of until the user chooses one: that of this computer's languages (`uk-UA`; `de` means Germany). */
export function homeCountry(languages: readonly string[], offered: readonly { code: string }[]): string {
  for (const language of languages) {
    const region = regionOf(language);
    // Without the list (an older service) the language alone decides.
    if (region && (offered.length === 0 || offered.some((country) => country.code === region))) return region;
  }
  return ELSEWHERE;
}

function regionOf(language: string): string | undefined {
  try {
    return new Intl.Locale(language).maximize().region;
  } catch {
    return undefined;
  }
}
