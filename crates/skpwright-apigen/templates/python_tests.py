"""Every getter against the document `to_json` writes, and every setter
against its getter, over the table at the end of this file.

The document is read by code that does not share the getters' glue, so it
says what each getter has to return. Run on the installed wheel.
"""

import base64
import json
import math
from pathlib import Path

import pytest

import skpwright

REPO = Path(__file__).resolve().parents[3]
CORPUS = REPO / "corpus"
FILES = [
    CORPUS / "2017" / "house.skp",
    CORPUS / "2025" / "genuine_scenes_2025.skp",
    CORPUS / "third-party" / "theater-2017.skp",
    # Every kind the API creates, which the three above do not hold.
    REPO / "crates" / "skpwright-apigen" / "tests" / "data" / "built-every-kind.skp",
]
SCHEMA = json.loads((REPO / "api" / "skpwright.schema.json").read_text("utf-8"))


def resolved(schema):
    while "$ref" in schema:
        schema = SCHEMA["$defs"][schema["$ref"].rsplit("/", 1)[1]]
    return schema


def filled(value, schema):
    """`value` with every key its schema has a default for."""
    schema = resolved(schema)
    for union in ("oneOf", "anyOf"):
        if union in schema:
            return filled(value, choice(value, schema[union]))
    if isinstance(value, dict):
        out = dict(value)
        for key, member in schema.get("properties", {}).items():
            if key not in out and "default" in member:
                out[key] = member["default"]
            if key in out:
                out[key] = filled(out[key], member)
        return out
    if isinstance(value, list) and isinstance(schema.get("items"), dict):
        return [filled(x, schema["items"]) for x in value]
    return value


def choice(value, choices):
    """The choice of a union that `value` is of."""
    for one in map(resolved, choices):
        if isinstance(value, dict):
            if "oneOf" in one or "anyOf" in one:
                return one
            if "properties" not in one:
                continue
            tag = one["properties"].get("type", {}).get("const")
            if tag is None or tag == value.get("type"):
                return one
        elif isinstance(value, list) and one.get("type") == "array":
            return one
    return {}


def same(got, held):
    """Whether what a getter returned is what the document holds."""
    if isinstance(got, bytes):
        return held == base64.b64encode(got).decode() or (held is None and not got)
    if isinstance(got, float) and not math.isfinite(got):
        return held == str(got).replace("inf", "Infinity").replace("nan", "NaN")
    if isinstance(got, bool) or isinstance(held, bool):
        return got is held
    if isinstance(got, (int, float)) and isinstance(held, str):
        # A 64-bit integer, or a number that is not finite.
        return str(got) == held
    if isinstance(got, str) and isinstance(held, int):
        return got == str(held)
    if isinstance(got, (list, tuple)):
        return (
            isinstance(held, list)
            and len(got) == len(held)
            and all(map(same, got, held))
        )
    if isinstance(got, dict):
        return isinstance(held, dict) and all(
            same(got.get(k), held.get(k)) for k in got.keys() | held.keys()
        )
    return got == held


def has_raw(value):
    """Whether a reference in it is in its raw form, which has no handle."""
    if isinstance(value, dict):
        return set(value) == {"raw"} or any(map(has_raw, value.values()))
    return isinstance(value, list) and any(map(has_raw, value))


def at(element, key):
    """The value under a dotted key; `.` is the element."""
    if key == ".":
        return element
    for part in key.split("."):
        if not isinstance(element, dict):
            return None
        element = element.get(part)
    return element


# What a getter returns for a key the writer leaves out, where the schema has
# no default: an empty list, and no page behavior.
LEFT_OUT = {"page_behavior": 0}


def public(value, held):
    """`held` without the state the document keeps beside a value's fields."""
    if isinstance(value, dict) and isinstance(held, dict):
        hidden = {"stored", "undecoded"} - value.keys()
        return {k: v for k, v in held.items() if k not in hidden}
    return held


def agrees(value, element, key, compare, default_layer):
    held = public(value, at(element, key))
    # `LEFT_OUT` says what an absent page behavior reads, so it is not let pass
    # as any value, as the table's "present" would have it.
    if key == "page_behavior":
        compare = "equal"
    if held is None:
        if value == [] or value == LEFT_OUT.get(key, held):
            return True
        # A layer left out is the default layer.
        if key == "layer" and value == default_layer:
            return True
    if compare == "equal":
        return same(value, held)
    if compare == "ref":
        return has_raw(held) or same(value, held)
    if compare == "present":
        if held is None:
            return True
        if isinstance(value, dict):
            return all(same(value.get(k), held[k]) for k in held)
        return has_raw(held) or same(value, held)
    if compare == "first":
        return same(value, held[0] if held else None)
    if compare == "fields":
        return all(same(v, held.get(k)) for k, v in value.items())
    if compare == "ids":
        return value == [x["id"] for x in held or []]
    if compare == "vertices":
        if isinstance(value, list):
            return [loop["vertices"] for loop in value] == (held or [])
        return value["vertices"] == held
    raise AssertionError(f"no comparison {compare}")


class Sample:
    """A model, its document and its entities by kind."""

    def __init__(self, path):
        self.model = skpwright.open(path)
        document = json.loads(self.model.to_json())
        self.document = filled(document, SCHEMA)
        self.elements = {}
        self._index(self.document)
        self.default_layer = self.model.default_layer()
        self.containers = ["root"]
        self.containers += [d.id() for d in self.model.definitions()]
        self.entities = {}
        for word, method, _, _, within in ENUMERATIONS:
            call = getattr(self.model, method)
            if within:
                found = [e for c in self.containers for e in call(c)]
            else:
                found = call()
            self.entities[word] = found

    def _index(self, value):
        if isinstance(value, dict):
            if isinstance(value.get("id"), str):
                self.elements[value["id"]] = value
            value = list(value.values())
        if isinstance(value, list):
            for x in value:
                self._index(x)

    def listed(self, key, container):
        """The elements of a container's list, or of a list of the model."""
        name = key.removeprefix("geometry.")
        if name != key:
            for run in self.document.get("geometry", []):
                if run.get("within", "root") == container:
                    return run.get(name, [])
            return []
        found = self.document.get(name, [])
        if container is None:
            return found
        return [x for x in found if x.get("within", "root") == container]


@pytest.fixture(scope="module", params=FILES, ids=[f.stem for f in FILES])
def sample(request):
    return Sample(request.param)


def test_every_enumeration_gives_the_documents_elements(sample):
    wrong = []
    for _, method, key, compare, within in ENUMERATIONS:
        if key is None:
            continue
        assert compare == "ids", method
        for container in sample.containers if within else [None]:
            args = [] if container is None else [container]
            got = [e.id() for e in getattr(sample.model, method)(*args)]
            held = [x["id"] for x in sample.listed(key, container)]
            if got != held:
                wrong.append((method, container, got[:5], held[:5]))
    assert not wrong, wrong[:10]


def test_every_getter_gives_what_the_document_holds(sample):
    wrong = []
    layer = sample.default_layer
    for word, method, key, compare in GETTERS:
        if word is None:
            value = getattr(sample.model, method)()
            if not agrees(value, sample.document, key, compare, layer):
                wrong.append(("Model", method, value, at(sample.document, key)))
            continue
        for entity in sample.entities[word]:
            element = sample.elements[entity.id()]
            value = getattr(entity, method)()
            if not agrees(value, element, key, compare, layer):
                wrong.append((entity.id(), method, value, at(element, key)))
                break
    assert not wrong, f"{len(wrong)} getters: " + repr(wrong[:8])[:4000]


# ---- setters


def follow(value, path):
    for part in path:
        if value is None:
            return None
        value = value[part]
    return value


def movable(value):
    """Whether a value of one entity can be another's: an anchor kept as the
    file has it cannot."""
    return not (isinstance(value, dict) and value.get("type") == "other")


def equal(a, b):
    """Equality in which a NaN equals itself."""
    if isinstance(a, float) and isinstance(b, float):
        return a == b or (math.isnan(a) and math.isnan(b))
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(map(equal, a, b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(equal(a[k], b[k]) for k in a)
    return a == b


def is_owner(model, text):
    """Whether an entity of this handle can hold attribute dictionaries."""
    try:
        model.attributes(text)
    except skpwright.Error as e:
        assert e.kind == "invalid_input", e
        return False
    return True


def keys_of(sample, setter):
    """What a setter of the model is called with before the value."""
    model = sample.model
    if setter == "set_point":
        return [[v.id()] for v in sample.entities["vertex"]]
    if setter == "set_attributes":
        owners = ["model"]
        owners += [e.id() for es in sample.entities.values() for e in es]
        return [[o] for o in owners if is_owner(model, o)]
    if setter == "set_active_section_plane":
        return [[c] for c in sample.containers]
    if setter == "set_procedure_kind_description":
        return [[k["name"]] for k in model.procedure_kinds()]
    raise AssertionError(f"no keys for {setter}")


def targets(sample, word, setter, getter, keyed):
    """For each thing a setter is called on: the setter, what reads its value
    back and the arguments before the value."""
    if word is not None:
        return [
            (getattr(e, setter), getattr(e, getter), [])
            for e in sample.entities[word]
        ]
    model = sample.model
    write = getattr(model, setter)
    read = getattr(model, getter)
    if setter == "set_procedure_kind_description":

        def description(name):
            return next(k for k in read() if k["name"] == name)

        return [
            (write, lambda name=key[0]: description(name), key)
            for key in keys_of(sample, setter)
        ]
    keys = keys_of(sample, setter) if keyed else [[]]
    return [(write, lambda k=key: read(*k), key) for key in keys]


@pytest.mark.parametrize("path", FILES, ids=[f.stem for f in FILES])
def test_every_setter_sets_what_its_getter_reads(path):
    sample = Sample(path)
    wrong = []
    for word, setter, getter, field, coupled, params, keyed in SETTERS:
        # A setter of the model can take what says which value it sets.
        values_of = params[keyed:]
        if setter == "set_procedure_kind_description":
            values_of = params[1:]
        found = targets(sample, word, setter, getter, keyed)
        values = [read() for _, read, _ in found]
        for i, (write, read, key) in enumerate(found):
            # A coupled setter is given the entity's own value; any other,
            # the next entity's.
            donor = values[i]
            # The model keeps the dictionary of its geographic location
            # whatever is set, so it too gets its own value.
            model_attributes = setter == "set_attributes" and key == ["model"]
            # The model's dictionaries are all that couples `set_attributes`;
            # another owner takes the next one's.
            own_only = coupled and setter != "set_attributes"
            if not own_only and not model_attributes:
                other = values[(i + 1) % len(values)]
                if movable(follow(other, field)):
                    donor = other
                elif not movable(follow(donor, field)):
                    continue
            value = follow(donor, field)
            if len(values_of) > 1:
                args = None if value is None else [value[p] for p, _ in values_of]
            elif value is None and not values_of[0][1]:
                args = None
            else:
                args = [value]
            if args is None:
                continue
            try:
                write(*key, *args)
                after = follow(read(), field)
            except Exception as e:  # noqa: BLE001 - reported with the rest
                wrong.append((setter, i, value, f"{type(e).__name__}: {e}"))
                break
            if not equal(after, value):
                wrong.append((setter, i, value, after))
                break
    assert not wrong, f"{len(wrong)} setters: " + repr(wrong[:8])[:4000]
