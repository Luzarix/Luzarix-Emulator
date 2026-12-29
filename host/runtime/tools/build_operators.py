# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds `operators.json` of `luz-signals`, the mobile operator catalog of the modem simulator (stage A5).

Source: github.com/pbakondy/mcc-mnc-list (MIT), pinned commit and SHA-256 below. Keeps operational
national networks, and from their `bands` the radio generations they run (2G GSM, 3G UMTS, 4G LTE,
5G NR). The licence text goes to `NOTICE.operators` next to it.
Usage: python build_operators.py
"""

import hashlib
import json
import re
import sys
import urllib.request
from pathlib import Path

COMMIT = "97bc165252bb9bb5b37946898ec556c29a38feb8"
BASE = f"https://raw.githubusercontent.com/pbakondy/mcc-mnc-list/{COMMIT}"
SHA256 = "42b5a970ce0fe1046428bc6aeadc3ae0459abccaec6efb907dc7a00ecaa5fa45"
DATA = Path(__file__).resolve().parents[3] / "vmm" / "crates" / "services" / "luz-signals" / "data"

RATS = (("gsm", r"\bGSM\b"), ("umts", r"\b(UMTS|HSPA|WCDMA|TD-SCDMA)\b"), ("lte", r"\b(LTE|TD-LTE)\b"),
        ("nr", r"\b5G\b"))


def fetch(name: str) -> bytes:
    with urllib.request.urlopen(f"{BASE}/{name}", timeout=60) as response:
        return response.read()


def main() -> int:
    raw = fetch("mcc-mnc-list.json")
    digest = hashlib.sha256(raw).hexdigest()
    if SHA256 and digest != SHA256:
        print(f"mcc-mnc-list.json changed: {digest}", file=sys.stderr)
        return 1
    entries = json.loads(raw)
    operators = []
    for entry in entries:
        if entry.get("status") != "Operational" or entry.get("type") != "National":
            continue
        mcc, mnc = entry.get("mcc") or "", entry.get("mnc") or ""
        if not (re.fullmatch(r"\d{3}", mcc) and re.fullmatch(r"\d{2,3}", mnc)):
            continue
        bands = entry.get("bands") or ""
        rats = [name for name, pattern in RATS if re.search(pattern, bands)]
        if not rats:
            continue
        operators.append({"mcc": mcc, "mnc": mnc, "country": entry.get("countryCode") or "",
                          "country_name": entry.get("countryName") or "",
                          "brand": entry.get("brand") or entry.get("operator") or "",
                          "operator": entry.get("operator") or entry.get("brand") or "", "rats": rats})
    operators.sort(key=lambda o: (o["country"], o["mcc"], o["mnc"]))
    DATA.mkdir(parents=True, exist_ok=True)
    catalog = {"source": f"github.com/pbakondy/mcc-mnc-list@{COMMIT}", "source_sha256": digest,
               "licence": "MIT (NOTICE.operators)", "operators": operators}
    (DATA / "operators.json").write_text(json.dumps(catalog, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
    licence = fetch("LICENSE").decode("utf-8")
    (DATA / "NOTICE.operators").write_text(
        f"Operator catalog derived from github.com/pbakondy/mcc-mnc-list ({COMMIT}).\n\n{licence}", encoding="utf-8")
    print(f"{len(operators)} operators, {len({o['country'] for o in operators})} countries, source sha256 {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
