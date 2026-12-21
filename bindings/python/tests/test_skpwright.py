"""Tests for the Python package `skpwright` (design D16, work package B5).

Written before the package exists. They use only the interface of D16
and the target names of D2. Outputs go to pytest's `tmp_path`; nothing
is written under `corpus/`.
"""

import json
from pathlib import Path

import pytest

import skpwright
from skpwright import Error, FileInfo, Model

REPO = Path(__file__).resolve().parents[3]
CORPUS = REPO / "corpus"
BOX = CORPUS / "2017" / "box.skp"
HATCH = CORPUS / "2027" / "f-hatch-pattern.skp"

STREAM_TARGETS = ("3", "4", "5", "6", "7", "8") + tuple(
    str(year) for year in range(2013, 2021)
)
ARCHIVE_TARGETS = tuple(str(year) for year in range(2021, 2028))
ALL_TARGETS = STREAM_TARGETS + ARCHIVE_TARGETS

assert len(ALL_TARGETS) == 21


def expected_inspect_target(name):
    """The `FileInfo.target` a file written for `name` reports (D5)."""
    return name


def expected_container(name):
    return "stream" if name in STREAM_TARGETS else "archive"


def expected_revision(name):
    if name in STREAM_TARGETS:
        return None
    return {"2021": 11, "2022": 13, "2023": 13, "2024": 14}.get(
        name, 18 if name == "2027" else 17
    )


def info_key(info):
    return (info.container, info.target, info.version, info.revision)


def assert_notes(notes):
    assert isinstance(notes, list)
    assert all(isinstance(note, str) for note in notes)


# --- module surface ------------------------------------------------------


def test_version_is_a_nonempty_string():
    assert isinstance(skpwright.__version__, str)
    assert skpwright.__version__


def test_targets_is_a_tuple_oldest_first():
    assert isinstance(skpwright.TARGETS, tuple)
    assert skpwright.TARGETS == ALL_TARGETS


def test_error_is_an_exception_class():
    assert issubclass(Error, Exception)


# --- every target from the corpus file ------------------------------------


@pytest.mark.parametrize("name", ALL_TARGETS)
def test_every_target_converts_box(tmp_path, name):
    dest = tmp_path / f"box-{name}.skp"
    notes = skpwright.convert(BOX, dest, to=name)

    assert_notes(notes)
    assert dest.is_file()
    assert dest.stat().st_size > 0

    info = skpwright.inspect(dest)
    assert isinstance(info, FileInfo)
    assert info.container == expected_container(name)
    assert info.target == expected_inspect_target(name)
    assert info.revision == expected_revision(name)
    assert isinstance(info.version, str) and info.version


@pytest.mark.parametrize("name", ALL_TARGETS)
def test_every_target_through_model_convert(name):
    model = skpwright.open(BOX.read_bytes())
    out, notes = model.convert(name)

    assert isinstance(out, bytes)
    assert len(out) > 0
    assert_notes(notes)

    info = skpwright.inspect(out)
    assert info.container == expected_container(name)
    assert info.target == expected_inspect_target(name)
    assert info.revision == expected_revision(name)


def test_inspect_box_is_a_2017_stream_file():
    info = skpwright.inspect(BOX)
    assert info.container == "stream"
    assert info.target == "2017"
    assert info.revision is None


# --- the D16 interface: sources -------------------------------------------


def test_open_accepts_str_pathlike_and_bytes():
    models = [
        skpwright.open(str(BOX)),
        skpwright.open(BOX),
        skpwright.open(BOX.read_bytes()),
    ]
    for model in models:
        assert isinstance(model, Model)
    keys = {info_key(model.info) for model in models}
    assert len(keys) == 1


def test_inspect_accepts_str_pathlike_and_bytes():
    infos = [
        skpwright.inspect(str(BOX)),
        skpwright.inspect(BOX),
        skpwright.inspect(BOX.read_bytes()),
    ]
    for info in infos:
        assert isinstance(info, FileInfo)
    assert len({info_key(info) for info in infos}) == 1


def test_model_info_matches_inspect():
    # inspect applies the same rule as Model.info without building a model (D5)
    assert info_key(skpwright.open(BOX).info) == info_key(skpwright.inspect(BOX))
    hatch = skpwright.open(HATCH)
    assert info_key(hatch.info) == info_key(skpwright.inspect(HATCH))


def test_fileinfo_fields_have_the_documented_types():
    info = skpwright.open(BOX).info
    assert isinstance(info, FileInfo)
    assert info.container in ("stream", "archive")
    assert info.target is None or isinstance(info.target, str)
    assert isinstance(info.version, str)
    assert info.revision is None or isinstance(info.revision, int)


def test_archive_source_reports_archive_container():
    info = skpwright.inspect(HATCH)
    assert info.container == "archive"
    assert info.target == "2027"
    assert info.revision == 18


# --- the D16 interface: Model -----------------------------------------------


def test_model_default_target_is_the_latest_release_for_every_file():
    assert skpwright.open(BOX).default_target() == "2027"
    assert skpwright.open(HATCH).default_target() == "2027"
    assert skpwright.TARGETS[-1] == "2027"


@pytest.mark.parametrize("name", [str(n) for n in range(9, 28)] + ["02017", " 2017"])
def test_short_forms_and_other_names_are_unknown_targets(name, tmp_path):
    with pytest.raises(ValueError, match="unknown target"):
        skpwright.open(BOX).convert(name)


def test_model_thumbnail_is_bytes_or_none():
    thumb = skpwright.open(BOX).thumbnail()
    assert thumb is None or isinstance(thumb, bytes)


def test_model_to_json_parses():
    text = skpwright.open(BOX).to_json()
    assert isinstance(text, str)
    json.loads(text)


def test_model_mesh_json_parses():
    text = skpwright.open(BOX).mesh_json()
    assert isinstance(text, str)
    json.loads(text)


def test_model_convert_returns_bytes_and_notes_pair():
    result = skpwright.open(BOX).convert("2017")
    assert isinstance(result, tuple)
    assert len(result) == 2
    out, notes = result
    assert isinstance(out, bytes) and out
    assert_notes(notes)
    assert skpwright.inspect(out).target == "2017"


def test_model_convert_to_2026_is_a_zip_archive():
    out, _ = skpwright.open(BOX).convert("2026")
    assert out[:4] == b"\xff\xfe\xff\x0e"
    assert b"PK\x03\x04" in out[:128]
    info = skpwright.inspect(out)
    assert info.container == "archive"
    assert info.target == "2026"
    assert info.revision == 17


def test_model_convert_round_trips_through_open():
    out, _ = skpwright.open(BOX).convert("2017")
    reopened = skpwright.open(out)
    assert info_key(reopened.info) == info_key(skpwright.inspect(out))
    assert reopened.info.target == "2017"


# --- the D16 interface: notes ------------------------------------------------


def test_convert_hatch_to_2017_has_notes(tmp_path):
    notes = skpwright.convert(HATCH, tmp_path / "hatch-2017.skp", to="2017")
    assert_notes(notes)
    assert notes, "a hatch pattern is dropped going to 2017, so a note is expected"


def test_model_convert_hatch_to_2026_has_notes():
    _, notes = skpwright.open(HATCH).convert("2026")
    assert_notes(notes)
    assert notes


def test_convert_hatch_to_2027_has_no_notes(tmp_path):
    notes = skpwright.convert(HATCH, tmp_path / "hatch-2027.skp", to="2027")
    assert_notes(notes)
    assert notes == []


def test_save_returns_notes(tmp_path):
    notes = skpwright.open(HATCH).save(tmp_path / "hatch-2017.skp", to="2017")
    assert_notes(notes)
    assert notes


# --- the D16 interface: save and convert to paths -----------------------------


def test_model_save_writes_the_target(tmp_path):
    dest = tmp_path / "box-2017.skp"
    notes = skpwright.open(BOX).save(dest, to="2017")
    assert_notes(notes)
    assert dest.is_file()
    assert skpwright.inspect(dest).target == "2017"


def test_model_save_accepts_str_path(tmp_path):
    dest = tmp_path / "box-2026.skp"
    skpwright.open(BOX).save(str(dest), to="2026")
    info = skpwright.inspect(dest)
    assert info.container == "archive"
    assert info.target == "2026"


def test_module_convert_accepts_str_paths(tmp_path):
    dest = tmp_path / "box-5.skp"
    notes = skpwright.convert(str(BOX), str(dest), to="5")
    assert_notes(notes)
    assert skpwright.inspect(str(dest)).target == "5"


def test_module_convert_returns_notes_list(tmp_path):
    notes = skpwright.convert(BOX, tmp_path / "box-2013.skp", to="2013")
    assert_notes(notes)


# --- exception types -------------------------------------------------------


def test_text_file_raises_error_in_open_and_inspect(tmp_path):
    bad = tmp_path / "bad.skp"
    bad.write_text("this is plain text, not a SketchUp file\n")

    with pytest.raises(Error):
        skpwright.open(bad)
    with pytest.raises(Error):
        skpwright.open(bad.read_bytes())
    with pytest.raises(Error):
        skpwright.inspect(bad)
    with pytest.raises(Error):
        skpwright.inspect(bad.read_bytes())


def test_text_file_raises_error_in_convert(tmp_path):
    bad = tmp_path / "bad.skp"
    bad.write_text("plain text\n")
    dest = tmp_path / "out.skp"
    with pytest.raises(Error):
        skpwright.convert(bad, dest, to="2017")


def test_non_sketchup_bytes_raise_error():
    for data in (b"hello world", b"\x00\x01\x02\x03 not a model"):
        with pytest.raises(Error):
            skpwright.open(data)
        with pytest.raises(Error):
            skpwright.inspect(data)


def test_damaged_archive_raises_error():
    data = skpwright.open(BOX).convert("2026")[0]
    with pytest.raises(Error):
        skpwright.open(data[: len(data) // 2])


def test_unknown_target_raises_value_error_everywhere(tmp_path):
    model = skpwright.open(BOX)
    for bad in ("2028", "abc", "0", "2017 "):
        with pytest.raises(ValueError):
            skpwright.convert(BOX, tmp_path / "x.skp", to=bad)
        with pytest.raises(ValueError):
            model.convert(bad)
        with pytest.raises(ValueError):
            model.save(tmp_path / "y.skp", to=bad)


def test_module_convert_refuses_existing_dest(tmp_path):
    dest = tmp_path / "exists.skp"
    sentinel = b"do not touch me"
    dest.write_bytes(sentinel)

    with pytest.raises(FileExistsError):
        skpwright.convert(BOX, dest, to="2017")
    assert dest.read_bytes() == sentinel


def test_module_convert_overwrites_with_force(tmp_path):
    dest = tmp_path / "exists.skp"
    sentinel = b"do not touch me"
    dest.write_bytes(sentinel)

    notes = skpwright.convert(BOX, dest, to="2017", force=True)
    assert_notes(notes)
    assert dest.read_bytes() != sentinel
    assert skpwright.inspect(dest).target == "2017"


def test_save_refuses_existing_dest(tmp_path):
    dest = tmp_path / "exists.skp"
    sentinel = b"do not touch me"
    dest.write_bytes(sentinel)

    with pytest.raises(FileExistsError):
        skpwright.open(BOX).save(dest, to="2017")
    assert dest.read_bytes() == sentinel


def test_save_overwrites_with_force(tmp_path):
    dest = tmp_path / "exists.skp"
    sentinel = b"do not touch me"
    dest.write_bytes(sentinel)

    notes = skpwright.open(BOX).save(dest, to="2017", force=True)
    assert_notes(notes)
    assert dest.read_bytes() != sentinel
    assert skpwright.inspect(dest).target == "2017"


def test_force_is_keyword_only(tmp_path):
    with pytest.raises(TypeError):
        skpwright.convert(BOX, tmp_path / "k.skp", "2017", True)


def test_fileinfo_repr_quotes_every_field_as_python_does():
    for source in (BOX, HATCH):
        info = skpwright.inspect(source)
        expected = (
            f"FileInfo(container={info.container!r}, target={info.target!r}, "
            f"version={info.version!r}, revision={info.revision!r})"
        )
        assert repr(info) == expected
    # the form the README and docs/SDK.md show
    out, _ = skpwright.open(BOX).convert("2026")
    assert repr(skpwright.inspect(out)) == (
        "FileInfo(container='archive', target='2026', "
        "version='{26.2.0}', revision=17)"
    )
    assert "target=None" not in repr(skpwright.inspect(BOX))
    assert "revision=None" in repr(skpwright.inspect(BOX))
