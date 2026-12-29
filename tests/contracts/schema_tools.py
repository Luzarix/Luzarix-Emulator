# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Helpers shared by the contract tests: load a schema and validate documents against it."""

import json
from functools import lru_cache
from pathlib import Path

from jsonschema import Draft202012Validator

DOCS = Path(__file__).resolve().parents[2] / "docs"


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


@lru_cache(maxsize=None)
def validator(schema_name: str) -> Draft202012Validator:
    schema = load_json(DOCS / schema_name)
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema)


def schema_errors(schema_name: str, document: dict) -> list[str]:
    errors = validator(schema_name).iter_errors(document)
    return [f"{'/'.join(map(str, e.absolute_path))}: {e.message}" for e in errors]
