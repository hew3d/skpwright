"""Models built in Python, call for call as `examples/acceptance.rs` of the
library builds them, written with time 0 and seed 0: the files are the Rust
example's, byte for byte. Then every call that removes, moves or keeps, and
the setters the generated tests leave out.

The Rust files come from the directory `SKPWRIGHT_ACCEPTANCE_DIR` names, or
from a run of the example, which needs cargo.
"""

import math
import os
import subprocess
from pathlib import Path

import pytest

import skpwright
from skpwright import (
    color,
    face_texture,
    rendering_options,
    transform,
)

REPO = Path(__file__).resolve().parents[3]

PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d494844520000000100000001080200000090"
    "7753de0000000c4944415478da63382127070002b601050a5ba606000000"
    "0049454e44ae426082"
)
PNG2 = bytes.fromhex(
    "89504e470d0a1a0a0000000d494844520000000100000001080200000090"
    "7753de0000000c4944415478da6390933b01000162 01052fe6708d000000"
    "0049454e44ae426082".replace(" ", "")
)
METRE = 39.37007874015748
ROOT = "root"


def add_box(m, within, at, size):
    def p(x, y, z):
        return (at[0] + size[0] * x, at[1] + size[1] * y, at[2] + size[2] * z)

    loops = [
        [p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0)],
        [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        [p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1)],
        [p(1, 1, 0), p(0, 1, 0), p(0, 1, 1), p(1, 1, 1)],
        [p(0, 1, 0), p(0, 0, 0), p(0, 0, 1), p(0, 1, 1)],
    ]
    return [m.add_face(within, ring, []) for ring in loops]


def built_box():
    m = skpwright.Model()
    add_box(m, ROOT, [0.0] * 3, [METRE] * 3)
    return m


def built_louver():
    m = skpwright.Model()
    post = m.add_definition("Post", "component")
    add_box(m, post, [0.0] * 3, [2.0, 4.0, 48.0])
    slat = m.add_definition("Slat", "component")
    add_box(m, slat, [0.0] * 3, [30.0, 3.0, 0.5])
    for x in (0.0, 32.0):
        m.add_instance(ROOT, post, transform.translation((x, 0.0, 0.0)))
    for i in range(12):
        at = (2.0, 0.5, 2.0 + 3.75 * i)
        m.add_instance(ROOT, slat, transform.translation(at))
    return m


def some_camera():
    return {
        "eye": [100.0, 100.0, 100.0],
        "up": [0.0, 0.0, 1.0],
        "perspective": True,
        "fov_deg": 35.0,
        "scale_2d": 1.0,
    }


def every_kind():
    """The model of `built_every_kind`, and the handle of each entity."""

    def t(x):
        return transform.translation((x, 0.0, 0.0))

    ids = {}
    m = skpwright.Model()
    red = ids["material"] = m.add_material("Red", color.new(200, 30, 30, 255))
    ids["textured"] = m.add_textured_material("Brick", PNG, (10.0, 10.0))
    folder = ids["layer_folder"] = m.add_layer_folder("Folder", None)
    walls = ids["layer"] = m.add_layer("Walls")
    m.layer(walls).set_folder(folder)
    part = ids["definition"] = m.add_definition("Part", "component")
    m.add_guide_point(part, (1.0, 1.0, 1.0))
    placed = ids["instance"] = m.add_instance(ROOT, part, t(10.0))
    instance = m.instance(placed)
    instance.set_name("Placed")
    instance.set_layer(walls)
    instance.set_material(red)
    inner, ids["group"] = m.add_group(ROOT, "Boxed", t(20.0))
    m.add_guide_point(inner, (2.0, 2.0, 2.0))
    _, ids["image"] = m.add_image(ROOT, PNG2, (5.0, 5.0), t(30.0))
    ids["guide"] = m.add_guide(ROOT, (1.0, 2.0, 3.0), (0.0, 0.0, 1.0), {})
    ids["guide_point"] = m.add_guide_point(ROOT, (4.0, 5.0, 6.0))
    plane = ids["section_plane"] = m.add_section_plane(ROOT, (0.0, 0.0, 1.0, -20.0))
    m.section_plane(plane).set_name("Cut")
    ids["polyline"] = m.add_polyline(
        ROOT, [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (1.0, 1.0, 0.0)]
    )
    font = ids["font"] = m.add_font({"family": "Arial", "size_pt": 12})
    ids["text"] = m.add_text(
        ROOT, "note", {"type": "point", "value": [7.0, 8.0, 9.0]}, {"font": font}
    )
    ids["dimension"] = m.add_dimension(
        ROOT,
        {"type": "point", "value": [0.0, 0.0, 0.0]},
        {"type": "point", "value": [10.0, 0.0, 0.0]},
        {},
    )
    style = ids["style"] = m.add_style("Look", rendering_options.sketchup_default())
    m.set_active_style(style)
    scene = ids["scene"] = m.add_scene("View")
    view = m.scene(scene)
    view.set_camera(some_camera())
    view.set_style(style)
    view.set_hidden_layers([walls])
    view.set_hidden_entities([placed])
    ids["watermark"] = m.add_watermark(
        {"name": "Mark", "image_bytes": PNG, "scale": 1.0}
    )
    ids["classification"] = m.add_classification(
        {"name": "IFC", "data": bytes([1, 2, 3])}
    )
    hatch = ids["hatch_pattern"] = m.add_hatch_pattern({"name": "Cross"})
    m.material(red).set_hatch(hatch)
    environment = ids["environment"] = m.add_environment({"name": "Dawn"})
    m.set_current_environment(environment)
    ids["snap"] = m.add_snap(part, {})
    ids["procedure"] = m.add_procedure(part, {"name": "proc"})
    return m, ids


def built_every_kind():
    return every_kind()[0]


def built_textured():
    m = skpwright.Model()
    size = (10.0, 10.0)
    brick = m.add_textured_material("Brick", PNG, size)
    blue = m.add_material("Blue", color.new(30, 60, 200, 255))
    top = add_box(m, ROOT, [0.0] * 3, [METRE] * 3)[1]
    pairs = [
        ((0.0, 0.0, METRE), (0.25, 0.25)),
        ((METRE, 0.0, METRE), (0.25 + METRE / 20.0, 0.25)),
        ((0.0, METRE, METRE), (0.25, 0.25 + METRE / 20.0)),
    ]
    placed = face_texture.identity()
    fitted = face_texture.fit((0.0, 0.0, 1.0), pairs, size)
    assert fitted is not None
    placed["front"] = list(fitted)
    placed["flags"] = [1, 0]
    face = m.face(top)
    face.set_front_material(brick)
    face.set_back_material(blue)
    face.set_texture(placed)
    return m


def add_arc(m, center, radius, end, segments):
    def point(i):
        a = end * i / segments
        return (
            center[0] + radius * math.cos(a),
            center[1] + radius * math.sin(a),
            center[2],
        )

    closed = end == math.tau
    edges = []
    for i in range(segments):
        nxt = 0 if closed and i + 1 == segments else i + 1
        edges.append(m.add_edge(ROOT, point(i), point(nxt)))
    arc = {
        "center": list(center),
        "normal": [0.0, 0.0, 1.0],
        "x_axis": [radius, 0.0, 0.0],
        "y_axis": [0.0, radius, 0.0],
        "radius": radius,
        "start_rad": 0.0,
        "end_rad": end,
    }
    return m.add_curve(ROOT, edges, arc)


def built_arcs():
    m = skpwright.Model()
    add_arc(m, (0.0, 0.0, 0.0), 20.0, math.tau, 24)
    add_arc(m, (60.0, 0.0, 0.0), 20.0, math.pi / 2, 6)
    return m


BUILT = {
    "built-box": built_box,
    "built-louver": built_louver,
    "built-every-kind": built_every_kind,
    "built-textured": built_textured,
    "built-arcs": built_arcs,
}


@pytest.fixture(scope="session")
def rust_files(tmp_path_factory):
    given = os.environ.get("SKPWRIGHT_ACCEPTANCE_DIR")
    if given:
        return Path(given)
    out = tmp_path_factory.mktemp("acceptance")
    subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--release",
            "-p",
            "skpwright",
            "--example",
            "acceptance",
            "--",
            str(out),
        ],
        cwd=REPO,
        check=True,
        capture_output=True,
    )
    return out


def written(m, release):
    env = {"unix_time": 0, "seed": 0}
    return m.to_bytes({"release": release, "env": env})["bytes"]


@pytest.mark.parametrize("name", BUILT)
def test_a_built_model_is_the_rust_examples(name, rust_files):
    m = BUILT[name]()
    for suffix, release in (("2017", "2017"), ("latest", "2027")):
        expected = (rust_files / f"{name}-{suffix}.skp").read_bytes()
        assert written(m, release) == expected, f"{name} for {release}"


def test_every_call_that_removes_moves_or_keeps():
    m, ids = every_kind()
    edges = [m.add_edge(ROOT, (0.0, 0.0, 50.0), (10.0, 0.0, 50.0))]
    edges.append(m.add_edge(ROOT, (10.0, 0.0, 50.0), (10.0, 10.0, 50.0)))
    curve = m.add_curve(ROOT, edges, None)
    spare = m.add_edge(ROOT, (0.0, 0.0, 60.0), (10.0, 0.0, 60.0))
    faces = add_box(m, ROOT, [50.0, 0.0, 0.0], [5.0] * 3)
    arc = m.curve(add_arc(m, (0.0, 90.0, 0.0), 5.0, math.pi / 2, 4)).edges()
    radial = m.add_radial_dimension(ROOT, arc[0], {})

    def listed(enumeration, *args):
        return [e.id() for e in getattr(m, enumeration)(*args)]

    target = m.add_definition("Target", "component")
    for move, enumeration, handle in (
        ("move_instance", "instances", ids["instance"]),
        ("move_image", "images", ids["image"]),
    ):
        getattr(m, move)(handle, target)
        assert handle not in listed(enumeration, ROOT)
        moved = listed(enumeration, target)
        assert len(moved) == 1
        getattr(m, move)(moved[0], ROOT)
        assert listed(enumeration, target) == []
    ids["instance"] = listed("instances", ROOT)[-1]

    kept = listed("edges", ROOT)
    m.retain_edges(ROOT, [e for e in kept if e != spare])
    assert spare not in listed("edges", ROOT)
    m.retain_faces(ROOT, faces[:-1])
    assert listed("faces", ROOT) == faces[:-1]

    def gone(remove, enumeration, handle, *args):
        count = len(listed(enumeration, *args))
        getattr(m, remove)(handle)
        assert len(listed(enumeration, *args)) == count - 1, remove

    gone("remove_radial_dimension", "radial_dimensions", radial, ROOT)
    gone("remove_curve", "curves", curve, ROOT)
    gone("remove_face", "faces", faces[0], ROOT)
    gone("remove_edge", "edges", m.add_edge(ROOT, (0, 0, 70), (1, 0, 70)), ROOT)
    for kind, enumeration in (
        ("text", "texts"),
        ("dimension", "dimensions"),
        ("guide", "guides"),
        ("guide_point", "guide_points"),
        ("section_plane", "section_planes"),
        ("polyline", "polylines"),
    ):
        gone(f"remove_{kind}", enumeration, ids[kind], ROOT)
    gone("remove_image", "images", listed("images", ROOT)[0], ROOT)
    gone("remove_instance", "instances", ids["instance"], ROOT)
    for kind, enumeration in (
        ("procedure", "procedures"),
        ("snap", "snaps"),
        ("environment", "environments"),
        ("hatch_pattern", "hatch_patterns"),
        ("classification", "classifications"),
        ("watermark", "watermarks"),
        ("scene", "scenes"),
        ("style", "styles"),
        ("font", "fonts"),
        ("layer", "layers"),
        ("layer_folder", "layer_folders"),
        ("material", "materials"),
        ("definition", "definitions"),
    ):
        gone(f"remove_{kind}", enumeration, ids[kind])

    m.add_material("Unused", color.new(1, 2, 3, 255))
    assert m.remove_unused_materials()
    m.add_layer("Unused")
    assert m.remove_unused_layers()
    m.add_group(ROOT, "Left", transform.identity())
    m.remove_instance(listed("instances", ROOT)[-1])
    m.remove_unplaced_groups()
    assert written(m, "2027")


def test_the_setters_the_generated_tests_leave_out():
    m, ids = every_kind()
    material = m.material(ids["textured"])
    material.set_color_alpha(100)
    assert material.color()["a"] == 100
    material.set_colorized(True)
    assert material.colorized() is True

    scene = m.scene(ids["scene"])
    scene.set_hidden_folders([ids["layer_folder"]])
    assert scene.page_extras()["hidden_layer_folders"] == [ids["layer_folder"]]
    assert written(m, "2027")


def test_uv_at_takes_a_size_without_a_material():
    m = built_textured()
    face = m.faces(ROOT)[1].id()
    point = (0.0, 0.0, METRE)
    sized = m.uv_at(face, "front", None, point, (10.0, 10.0))
    assert sized is not None
    assert sized == pytest.approx((0.25, 0.25))
    brick = m.materials()[0].id()
    assert m.uv_at(face, "front", brick, point) == pytest.approx(sized)
    with pytest.raises(skpwright.Error) as refused:
        m.uv_at(face, "front", None, point)
    assert refused.value.kind == "invalid_input"


def test_from_json_reads_text_and_bytes():
    m = built_every_kind()
    text = m.to_json()
    data = m.to_json_bytes()
    assert data == text.encode()
    for source in (text, data):
        loaded = skpwright.Model.from_json(source)
        assert loaded["model"].to_json() == text
        assert loaded["notes"] == []
        assert loaded["labels"]["material:0"] == "material:0"
    assert written(skpwright.Model.from_json(text)["model"], "2027") == written(
        m, "2027"
    )


def test_a_built_model_has_no_file_to_tell_of():
    info = skpwright.Model().info
    assert info.container is None
    assert info.target is None
    assert info.version is None
    assert info.revision is None


def test_errors_carry_their_kind(tmp_path):
    m, ids = every_kind()
    text = m.to_json()
    box = REPO / "corpus" / "2017" / "box.skp"
    archive = (REPO / "corpus" / "2026" / "box.skp").read_bytes()
    cases = [
        ("no_such_entity", lambda: m.remove_layer("layer:999")),
        ("invalid_input", lambda: m.remove_layer("wall")),
        ("not_sketch_up", lambda: skpwright.open(b"plain text")),
        ("limit", lambda: skpwright.open(box, {"work": 1})),
        ("limit", lambda: skpwright.inspect_with(archive, {"work": 1})),
        ("limit", lambda: skpwright.Model.parse(box.read_bytes(), {"work": 1})),
        ("limit", lambda: skpwright.Model.from_json_with(text, {"work": 1})),
        ("invalid_input", lambda: skpwright.Model.from_json("{")),
    ]
    for i, (kind, call) in enumerate(cases):
        with pytest.raises(skpwright.Error) as raised:
            call()
            print(f"case {i} did not fail")
        assert raised.value.kind == kind
    layer = m.layer(ids["layer"])
    m.remove_layer(ids["layer"])
    with pytest.raises(skpwright.Error) as raised:
        layer.name()
    assert raised.value.kind == "no_such_entity"
    with pytest.raises(FileNotFoundError):
        skpwright.Model.read(tmp_path / "absent.skp")


def test_an_argument_with_no_form_is_refused():
    m = skpwright.Model()
    loop = []
    loop.append(loop)
    for value in (loop, {"name": object()}, {"name": b"bytes"}, {1: 2}):
        with pytest.raises(skpwright.Error) as raised:
            m.add_classification(value)
        assert raised.value.kind == "invalid_input"


def test_a_change_during_a_read_is_refused():
    """A change while another thread reads the model raises `RuntimeError`."""
    import threading

    m = skpwright.open(REPO / "corpus" / "third-party" / "theater-2017.skp")
    stop = threading.Event()

    def read():
        while not stop.is_set():
            m.to_json()

    reader = threading.Thread(target=read)
    reader.start()
    try:
        for i in range(10_000_000):
            try:
                m.add_layer("L")
            except RuntimeError:
                break
        else:
            pytest.fail("no change met a read")
    finally:
        stop.set()
        reader.join()
    assert m.to_json()
