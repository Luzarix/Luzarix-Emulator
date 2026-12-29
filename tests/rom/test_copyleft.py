# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""What a release has to publish the source of beside the kernel (rom/pipeline/copyleft.json, copyleft_notice.py)."""

import gzip
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(REPO / "rom" / "pipeline"), str(REPO / "rom" / "kernel")]

import copyleft_notice  # noqa: E402
import fetch_sources  # noqa: E402
import pack_manifest  # noqa: E402

LISTED = json.loads(copyleft_notice.LIST.read_text(encoding="utf-8"))
NOTICE = """<licenses>
<file-name contentId="a1" lib="iptables_v1.8.11">/system/bin/iptables</file-name>
<file-name contentId="a1" lib="newtool">/system/bin/newtool</file-name>
<file-name contentId="b2" lib="toybox">/system/bin/toybox</file-name>
<file-content contentId="a1"><![CDATA[GNU GENERAL PUBLIC
 LICENSE Version 2]]></file-content>
<file-content contentId="b2"><![CDATA[Permission to use, copy, modify]]></file-content>
</licenses>"""


def test_every_archive_is_pinned_and_becomes_a_licence_entry():
    archives = LISTED["archives"]
    assert len({archive["file"] for archive in archives}) == len(archives)
    assert all(re.fullmatch("[0-9a-f]{40}", archive["revision"]) for archive in archives)
    entries = pack_manifest.copyleft()
    assert [entry["spdx"] for entry in entries] == [archive["spdx"] for archive in archives]
    assert all(entry["sources_url"].startswith("https://") for entry in entries)
    assert pack_manifest.SOURCE_BUILD["source"]["build_id"] == LISTED["build_id"], "a new source image needs a new list"


def test_an_archive_may_come_from_elsewhere():
    ffmpeg = next(archive for archive in LISTED["archives"] if "ffmpeg" in archive["project"])
    assert fetch_sources.url(LISTED["base"], ffmpeg).startswith("https://chromium.googlesource.com/chromium/third_party/")
    assert fetch_sources.url(LISTED["base"], LISTED["archives"][0]).startswith("https://android.googlesource.com/platform/")


def test_what_the_list_lacks_is_named(tmp_path, monkeypatch, capsys):
    components = copyleft_notice.found(NOTICE)
    assert set(components) == {"iptables_v1.8.11", "newtool"}
    assert copyleft_notice.missing(components, LISTED) == {"newtool": {"/system/bin/newtool"}}
    file = tmp_path / "system.xml.gz"
    file.write_bytes(gzip.compress(NOTICE.encode()))
    monkeypatch.setattr(sys, "argv", ["copyleft_notice.py", str(file)])
    assert copyleft_notice.main() == 1
    assert "newtool: /system/bin/newtool" in capsys.readouterr().out
