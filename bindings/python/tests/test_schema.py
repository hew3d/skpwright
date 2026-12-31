"""The installed package holds the JSON schema of the documents."""

import importlib.resources
import pathlib

REPO = pathlib.Path(__file__).resolve().parents[3]


def test_the_schema_is_in_the_package():
    held = importlib.resources.files("skpwright") / "skpwright.schema.json"
    assert held.read_bytes() == (REPO / "api" / "skpwright.schema.json").read_bytes()
