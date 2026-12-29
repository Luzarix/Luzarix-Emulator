# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Contract luz_recipe 1.0 (ADR 0033): the example and the text of docs/recipe.md validate against the schema."""

import json
import re

import pytest

from schema_tools import DOCS, load_json, schema_errors

SCHEMA = "recipe.schema.json"
EXAMPLE = DOCS / "examples" / "recipe"


def test_the_example_validates_and_is_complete():
    recipe = load_json(EXAMPLE / "recipe.json")
    assert schema_errors(SCHEMA, recipe) == []
    named = [entry["from"] for entry in recipe["files"]] + [entry["file"] for entry in recipe["scripts"]]
    assert [name for name in named if not (EXAMPLE / name).is_file()] == []


def test_the_recipe_of_the_document_validates():
    text = (DOCS / "recipe.md").read_text(encoding="utf-8")
    recipes = [json.loads(block) for block in re.findall(r"```json\n(.*?)```", text, re.S)]
    assert len(recipes) == 1
    assert schema_errors(SCHEMA, recipes[0]) == []


@pytest.mark.parametrize(
    "change",
    [
        {"luz_recipe": "2.0"},
        {"name": ""},
        {"init": []},
        {"properties": {"ro.product.model": "x"}},
        {"remove": ["/system/app/Camera2"]},
        {"files": [{"from": "a", "to": "/vendor/a"}]},
        {"files": [{"from": "a", "to": "/product/bin/a", "mode": "4755"}]},
        {"scripts": [{"file": "a.sh", "timeout_s": 601}]},
        {"apps": [{"file": "a.apk", "install": "root"}]},
    ],
    ids=["version", "name", "member", "property", "remove", "partition", "mode", "timeout", "install"],
)
def test_a_broken_recipe_is_rejected(change):
    recipe = load_json(EXAMPLE / "recipe.json") | change
    assert schema_errors(SCHEMA, recipe) != []
