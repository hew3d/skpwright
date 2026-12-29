"""Hostile inputs (design D15): no call may panic. Every file of the hostile
set and five corpus files, each with 200 mutations from a fixed generator,
go through inspect, open, to_json, mesh_json, thumbnail, convert and save. A
panic in the library reaches Python as skpwright.Error with the text "the
library panicked", and fails the test.
"""

import pathlib

import pytest

import skpwright

REPO = pathlib.Path(__file__).resolve().parents[3]
HOSTILE = REPO / "crates" / "skpwright" / "tests" / "data" / "hostile"
CORPUS = [
    REPO / "corpus" / name
    for name in (
        "2017/box.skp",
        "2017/curve.skp",
        "2017/instance-scaled.skp",
        "2026/box.skp",
        "2026/curve.skp",
    )
]
INPUTS = sorted(HOSTILE.iterdir()) + CORPUS
MASK = (1 << 64) - 1


class Xorshift:
    """A xorshift generator; a fixed seed per input keeps every run the same."""

    def __init__(self, seed):
        self.state = (seed & MASK) or 1

    def next(self):
        x = self.state
        x ^= (x << 13) & MASK
        x ^= x >> 7
        x ^= (x << 17) & MASK
        self.state = x
        return x


def cases(base, index):
    """The base input, then 200 copies with one to four bytes replaced."""
    rng = Xorshift(0x9E3779B97F4A7C15 ^ (index + 1))
    yield base
    for _ in range(200):
        data = bytearray(base)
        if data:
            for _ in range(1 + rng.next() % 4):
                data[rng.next() % len(data)] = rng.next() & 0xFF
        yield bytes(data)


def check(error):
    assert "the library panicked" not in str(error), str(error)


@pytest.mark.parametrize("index", range(len(INPUTS)))
def test_mutated_input_does_not_panic(index, tmp_path):
    dest = tmp_path / "out.skp"
    for data in cases(INPUTS[index].read_bytes(), index):
        try:
            skpwright.inspect(data)
        except Exception as e:  # noqa: BLE001 - every failure is checked
            check(e)
        try:
            model = skpwright.open(data)
        except Exception as e:  # noqa: BLE001
            check(e)
            continue
        for call in (
            model.to_json,
            model.mesh_json,
            model.thumbnail,
            lambda: model.convert("2027"),
            lambda: model.save(dest, "2017", force=True),
        ):
            try:
                call()
            except Exception as e:  # noqa: BLE001
                check(e)
