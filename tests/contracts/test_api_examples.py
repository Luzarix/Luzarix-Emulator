# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Contract lea/1: the exchanges in docs/examples/api-*.json validate against docs/api.schema.json (WU-API-01).

Checked independently of the Rust types: every message against the message schema, every params member against
its method's params schema (`x-lea-methods`), every result against its result schema, every event payload against
`x-lea-events`; `device.call` params and results are LVMP's and are checked against `docs/lvmp.schema.json`.
"""

import pytest
from jsonschema import Draft202012Validator

from schema_tools import DOCS, load_json, schema_errors

SCHEMA_NAME = "api.schema.json"
EXAMPLES = sorted(DOCS.glob("examples/api-*.json"))


def table_errors(schema: dict, table: str, name: str, member: str, value) -> list[str]:
    ref = schema[table][name][member]
    if ref is None:
        return [] if value is None else [f"{name} takes no {member}"]
    if ref is True:                                             # any value (`device.call` result)
        return []
    validator = Draft202012Validator({**ref, "$defs": schema["$defs"]})
    return [e.message for e in validator.iter_errors(value)]


def test_tables_match_the_message_schema():
    schema = load_json(DOCS / SCHEMA_NAME)
    request_methods = {v["properties"]["method"]["const"] for v in schema["$defs"]["Request"]["oneOf"]}
    assert request_methods == set(schema["x-lea-methods"])
    assert schema["x-lea-version"] == "1.9"


def test_examples_exist():
    assert len(EXAMPLES) >= 2


@pytest.mark.parametrize("path", EXAMPLES, ids=lambda p: p.name)
def test_example_validates(path):
    api, lvmp = load_json(DOCS / SCHEMA_NAME), load_json(DOCS / "lvmp.schema.json")
    pending = {}
    for index, entry in enumerate(load_json(path)):
        message, where = entry["message"], f"{path.name} #{index}"
        assert schema_errors(SCHEMA_NAME, message) == [], where
        if "method" in message and "id" in message:
            method, params = message["method"], message.get("params")
            assert table_errors(api, "x-lea-methods", method, "params", params) == [], where
            if method == "device.call":
                inner = params["method"]
                assert table_errors(lvmp, "x-lvmp-methods", inner, "params", params.get("params")) == [], where
            pending[str(message["id"])] = (method, params)
        elif "method" in message:
            assert table_errors(api, "x-lea-events", message["method"], "params", message["params"]) == [], where
        else:
            method, params = pending.pop(str(message["id"]))
            if "result" in message:
                assert table_errors(api, "x-lea-methods", method, "result", message["result"]) == [], where
                if method == "device.call":
                    assert table_errors(lvmp, "x-lvmp-methods", params["method"], "result",
                                        message["result"]) == [], where
    assert pending == {}, path.name
