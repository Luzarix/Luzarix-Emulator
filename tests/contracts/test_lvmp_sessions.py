# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Contract lvmp/1: recorded sessions validate against docs/lvmp.schema.json (WU-A0-05).

Checked independently of the Rust types: every message against the message schema, every result against
the result schema of its method (`x-lvmp-methods`), and every rejected request gets the matching error.
"""

import json
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from schema_tools import DOCS, load_json, schema_errors

SCHEMA_NAME = "lvmp.schema.json"
SESSIONS = sorted((Path(__file__).resolve().parents[1] / "lvmp" / "sessions").glob("*.jsonl"))
REJECTION_KINDS = {"parse_error", "invalid_request", "method_not_found", "invalid_params"}


def lvmp_schema() -> dict:
    return load_json(DOCS / SCHEMA_NAME)


def result_errors(schema: dict, method: str, result) -> list[str]:
    ref = schema["x-lvmp-methods"][method]["result"]
    validator = Draft202012Validator({**ref, "$defs": schema["$defs"]})
    return [e.message for e in validator.iter_errors(result)]


def read_session(path: Path) -> tuple[dict, list[dict]]:
    lines = path.read_text(encoding="utf-8").splitlines()
    return json.loads(lines[0]), [json.loads(line) for line in lines[1:]]


def test_methods_table_matches_request_schema():
    schema = lvmp_schema()
    request_methods = {v["properties"]["method"]["const"] for v in schema["$defs"]["Request"]["oneOf"]}
    assert request_methods == set(schema["x-lvmp-methods"])
    assert schema["x-lvmp-version"] == "1.12"                   # ADR 0004, 0005, 0006, 0007, 0012, 0014, 0016, 0018, 0022, 0024, 0030, 0032


def test_sessions_exist():
    assert SESSIONS, "no recorded sessions in tests/lvmp/sessions"


def check_client(schema: dict, message: dict, pending: dict) -> None:
    pending[message["id"]] = (message["method"], schema_errors(SCHEMA_NAME, message) == [])


def check_server(schema: dict, message: dict, pending: dict) -> None:
    assert schema_errors(SCHEMA_NAME, message) == []
    if "id" not in message:
        return
    method, valid_request = pending.pop(message["id"])
    if not valid_request:
        assert message["error"]["data"]["kind"] in REJECTION_KINDS, f"{method}: rejection kind"
    elif "result" in message:
        assert result_errors(schema, method, message["result"]) == [], method


@pytest.mark.parametrize("path", SESSIONS, ids=lambda p: p.name)
def test_session_messages_follow_the_contract(path):
    schema = lvmp_schema()
    header, entries = read_session(path)
    # A session recorded under an older minor of the same major stays valid (minors are additive).
    major, minor = header["lvmp"].split(".")
    schema_major, schema_minor = schema["x-lvmp-version"].split(".")
    assert header["lvmp_session"] == 1 and major == schema_major and int(minor) <= int(schema_minor)
    pending = {}
    last_t = 0
    for entry in entries:
        assert entry["t_ms"] >= last_t, "time goes forward"
        last_t = entry["t_ms"]
        check = check_client if entry["from"] == "client" else check_server
        check(schema, entry["message"], pending)
    assert pending == {}, f"unanswered requests: {pending}"


def test_broken_result_is_caught():
    schema = lvmp_schema()
    assert result_errors(schema, "vm.status", {"state": "flying", "uptime_ms": 1}) != []
