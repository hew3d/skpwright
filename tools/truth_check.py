#!/usr/bin/env python3
"""Check the schema 2 dumps under corpus/truth, and define their shape.

usage:
    truth_check.py <truth dir>              check every dump and the scope
    truth_check.py --partial <truth dir>    the same, a missing dump allowed
    truth_check.py --list-scope [<truth dir>]
                                            print the files a dump is made for

The corpus is the parent of the truth dir. Stdlib only; nothing is ever
written. Exit status: 0 clean, 1 a check failed, 2 bad arguments.

A dump is what SketchUp Make 2017 reports about one .skp file. This text is
the contract for the script that writes it.

FILES
    corpus/truth/<dir>/<name>.json.gz for the file corpus/<dir>/<name>.skp. In scope: every .skp directly in 2017, 3,
    4, 5, 6, 7, 8, 2013, 2014, 2015, 2016, pairs/make2017,
    pairs/make2017-older and pairs/anchors, plus
    third-party/theater-2017.skp. A name ending in "~.skp" is skipped.
    Every dump is stored gzipped, written by Python's
    gzip.compress(data, mtime=0); a raw .json fails. The limits count
    compressed bytes. A .json.gz over 5,000,000 bytes is not
    committed: it is named in corpus/truth/pinned.sha256, one line
    "<sha256>  <dir>/<name>.json.gz" (the hash of the compressed file), and
    counts as present; it is read from $SKPWRIGHT_TRUTH_DIR when that is
    set. corpus/truth/excluded.txt lists the files with no dump, one
    "<corpus-relative path> <reason>" per line; blank lines and lines
    starting with "#" are ignored. Besides dumps only excluded.txt,
    pinned.sha256 and README.md may be in the truth dir.

VALUES
    Encoding is UTF-8 JSON. No object has a key twice.
    Nothing is rounded, converted, elided or summarized. Lengths are
    inches (a plain number, never formatted text), areas square inches,
    angles as reported. Ids that SketchUp keeps are not written, apart from
    persistent ids and guids.
    number   a JSON number printed as the shortest text that reads back to
             the same double; a non-finite value is the string "NaN",
             "Infinity" or "-Infinity"
    int      a JSON integer
    scalar   the value as reported, an integer or a string (enumerations)
    string   a JSON string
    bool     true or false
    point    [x, y, z] numbers (also used for vectors)
    plane    [a, b, c, d] numbers, or [point, point] (a point and a
             normal), in the form reported
    color    [r, g, b, a] integers 0 to 255
    matrix   16 numbers, a transformation's array exactly as reported
    T|null   T, or null where SketchUp reports nil for that object
    [T]      a list of T, possibly empty
    A string that names a file (source, source_path, file_name) is cut to
    its base name by the script, at both "/" and "\\". No string of the
    inflated text of any dump holds "/Users/", a drive-letter path or a
    backslash path.

KEYS
    Every key listed for an object is present in every such object, with
    one exception: a key the console does not offer is named in the dump's
    "unavailable" list as "<kind>.<key>" and is then absent from every
    object of that kind. <kind> is the heading used below. null is not a
    way to say "not offered". The keys marked (optional) are present
    exactly where SketchUp reports them. No other key is allowed.
    These identify an object and cannot be listed as unavailable: every
    entity's "kind", layer.name, material.name, style.name, scene.name,
    definition.name, definition.kind, definition.entities, edge.start,
    edge.end, curve.kind, curve.first_edge, face.outer, face.holes,
    loop.points, text_anchor.point, group.definition, group.transform, instance.definition,
    instance.transform, image.origin, text.content, anchor.point,
    dimension.start, dimension.end, section_plane.plane, guide.point,
    guide.direction, guide_point.point, dictionary.name.
    Every other key can be listed, "polyline.points", "anchor.attached"
    and "anchor.path" among them. A text's anchor is kind
    "text_anchor", a dimension's kind "anchor".
    A thing that raises is recorded in "errors"; a committed dump has
    "errors": [].

TOP LEVEL, keys in this order
    truth        {"schema": 2, "script": int >= 1, "sketchup": string}
                 "script" is the script's own number, raised with every
                 change to what it writes; all dumps carry the same one.
                 "sketchup" is the version SketchUp reports.
    source       string, the base name of the .skp file, with ".skp"
    unavailable  [string], each "<kind>.<key>"
    errors       [string]
    model        object, kind "model"
    layers       [layer]
    materials    [material]
    styles       [style]
    scenes       [scene]
    definitions  [definition], every definition of the model: components,
                 groups and images
    entities     [entity], the model's own (root) entities

kind "model"
    title                  string
    description            string
    guid                   string
    units                  bag: the UnitsOptions option set
    camera                 camera (the current view)
    rendering              bag: the model's rendering options, every key
    shadows                bag: the model's shadow settings, every key
    axes                   axes
    animation              animation
    active_layer           string, a layer's name
    active_section_plane   reference to a section_plane | null
    selected_scene         string, a scene's name | null
    active_style           string, a style's name | null
    geo_location           bag | null: the entries of the model's
                           "GeoReference" attribute dictionary; null when
                           the model has none
    current_material       string, a material's name | null
    anti_aliased_textures  bool | null
    text_defaults          text_defaults | null
    dimension_defaults     dimension_defaults | null
    attributes             attributes
    owner_attributes       owner_attributes: the dictionaries of the objects
                           that are not entities of a list
    name, tags             string
    georeferenced          bool
    datum                  string | null
    product_family         scalar | null
    classifications        [string], the names of the loaded schemas
    named_options          bag | null: the NamedOptions option set; null
                           when it has no key
    behavior               behavior | null, the model's own
    active_path            [reference to a group or instance] | null, the
                           open editing context
    styles_active_style    string, the name of the styles' active style |
                           null ("active_style" above is the selected one)
    active_style_changed   bool
    model_attributes       attributes: what the model reports as its "model
                           attribute dictionaries"

    A bag is a non-empty object whose keys are the names SketchUp lists for
    that option set, all of them. Each value is null, bool, number, string,
    or a list of 3 or 4 numbers (a color as [r, g, b, a], a point or vector
    as [x, y, z]). A time is an int, seconds since 1970-01-01 UTC.

kind "owner_attributes" (each value is attributes)
    in the model:  rendering_options, shadow_info, axes, materials, layers,
                   definitions, scenes, styles (the last five are the
                   collection objects themselves)
    in a scene:    rendering_options, shadow_info, axes (the scene's own
                   copies)

kind "camera"
    eye, target, up          point
    perspective              bool
    fov_deg                  number | null, the field of view as reported
    fov_is_height            bool | null, the field of view is vertical
    parallel_height          number | null, the view height of a parallel
                             projection
    two_point_perspective    bool
    description              string
    aspect_ratio             number
    scale_2d                 number
    offset_2d                point, the 2D center as reported
    image_width              number
    focal_length             number
    is_2d                    bool

kind "axes"
    origin, x, y, z          point

kind "animation" (the page and slideshow option sets)
    transitions              bool ("ShowTransition")
    transition_s             number ("TransitionTime")
    delay_s                  number ("SlideTime")
    loop_slideshow           bool ("LoopSlideshow")

kind "text_defaults"
    font, screen_font        font | null
    arrow, leader            scalar
    leader_text_color        color
    screen_text_color        color

kind "dimension_defaults"
    font                     font | null
    aligned                  bool
    arrow, text_position     scalar
    color                    color
    highlight_non_associated, radius_prefix, hide_foreshortened,
    hide_small               bool

kind "font"
    family                   string
    bold, italic             bool
    size_pt                  int, the point size
    model_height             bool, sized by a height in the model
    height                   number, that height in inches

kind "layer"
    name                     string
    visible                  bool
    color                    color
    page_behavior            int
    attributes               attributes
    persistent_id            int (optional)

kind "material"
    name, display_name       string
    color                    color
    opacity                  number, the alpha from 0 to 1
    colorize_type            int
    colorized                bool
    texture                  texture | null
    colorize_deltas          [number] | null
    material_type            int
    use_alpha                bool
    attributes               attributes
    persistent_id            int (optional)

kind "texture"
    file_name                string, base name
    size                     [number, number], width and height in inches
    pixel_size               [int, int], the image's width and height
    texture_average          color | null, the average color
    attributes               attributes
    persistent_id            int (optional)

kind "style"
    name, description        string
    guid                     string
    active                   bool, it is the model's selected style
    attributes               attributes
    persistent_id            int (optional)

kind "scene"
    name, description, label string
    saved                    saved: the "use" flags
    camera                   camera | null
    rendering                bag | null, the settings the scene holds
    shadows                  bag | null
    axes                     axes | null
    style_name               string, a style's name | null
    hidden_layers            [string], layer names
    hidden_entities          [reference]
    active_section_planes    [reference to a section_plane]
    transition_s, delay_s    number, the scene's own times as reported
    in_animation             bool
    attributes               attributes
    owner_attributes         owner_attributes
    persistent_id            int (optional)
    Each value is what SketchUp reports, whether or not its use flag is on.

kind "saved" (all bool)
    camera, rendering_options, style, shadow_info, axes, hidden,
    hidden_layers, section_planes
    one for each "use ..." flag of a scene; a flag the console offers
    beyond these is a change to this schema

kind "definition"
    name                     string
    guid, description        string
    kind                     "component", "group" or "image"
    behavior                 behavior
    point                    point | null, the insertion point
    source_path              string, base name of the source file, or ""
    internal                 bool
    layer                    string, a layer's name | null
    material                 string, a material's name | null
    hidden, casts_shadows,
    receives_shadows         bool, the definition's own
    attributes               attributes
    entities                 [entity]
    persistent_id            int (optional)
    Every definition is written with all its entities, whatever its size.

kind "behavior"
    glues_to_surface         bool
    snap                     scalar, the snap value
    cuts_opening             bool
    always_faces_camera      bool
    shadows_face_sun         bool
    no_scale_mask            int
    attributes               attributes
    persistent_id            int (optional)

ENTITIES
    Each entity is an object whose "kind" is one of edge, face, group,
    instance, image, text, dimension, radial_dimension, section_plane,
    guide, guide_point, polyline. Anything else SketchUp lists goes into
    "errors". A curve is not listed: its edges carry it. Every entity has
        layer                string, a layer's name
        hidden               bool
        material             string, a material's name | null
        casts_shadows        bool
        receives_shadows     bool
        attributes           attributes
        persistent_id        int (optional)
    ("material" of a face is instead front_material and back_material.)
    A group's dictionaries are those of the group's entity.

kind "edge"
    start, end               point
    soft, smooth             bool
    curve                    curve | null
    vertex_attributes        [attributes, attributes]: the start vertex's
                             and the end vertex's
    vertex_persistent_ids    [int, int] (optional)

kind "curve" (inside an edge; every edge of one curve carries an equal one)
    kind                     "curve" or "arc"
    first_edge               [point, point], start and end of the curve's
                             first member edge
    member_count             int
    is_polygon               bool
    center, normal,
    x_axis, y_axis           point | null (null unless an arc)
    radius, start_rad,
    end_rad                  number | null (null unless an arc)
    attributes               attributes
    persistent_id            int (optional)

kind "face"
    outer                    loop
    holes                    [loop], the inner loops
    normal                   point
    front_material,
    back_material            string, a material's name | null
    area                     number
    plane                    plane
    glued_instances          [reference to a group, instance or image]
    texture_projection_front,
    texture_projection_back  point | null, the projection vector
    Has no "material" key.

kind "loop"
    points                   [point], 3 or more, in loop order
    attributes               attributes
    persistent_id            int (optional)
    uv_front, uv_back        [[u, v]] | null: one pair of numbers for each
                             point, in the order of "points"; non-null
                             exactly when the face's own material on that
                             side has a texture. u and v are the console's
                             homogeneous u and v divided by its q.

kind "group" and kind "instance"
    definition               string, a definition's name
    name                     string, the instance's own name
    description              string, the instance's own description
    transform                matrix
    locked                   bool
    guid                     string
    glued_to                 reference | null

kind "image"
    definition               string, the image definition's name | null
    file_name                string, base name
    size                     [number, number], width and height in inches
    pixel_size               [int, int]
    transform                matrix
    origin, normal           point
    rotation                 number, as reported

kind "text"
    content                  string
    anchor                   text_anchor
    leader_offset            point | null, the leader vector; null for a
                             screen text
    leader                   scalar, the leader kind
    arrow                    scalar, the arrow kind
    screen_position          [number, number] | null
    view_direction           point
    leader_hidden            bool
    font                     font | null
    has_leader               bool
    line_weight              scalar

kind "anchor" (of a dimension) and kind "text_anchor"
    point                    point | null, the point as reported
    attached                 reference | null, the entity it is attached to
    path                     [reference to a group or instance], the
                             placements leading to "attached", outermost
                             first; [] for an entity of the same list

kind "dimension" (linear)
    start, end               anchor
    offset_vector            point
    text                     string, the text as reported: the override, or
                             the formatted measurement
    text_position            scalar, the position along the dimension line
    aligned_text_position    scalar, the position against the line of an
                             aligned text
    aligned                  bool
    arrow                    scalar
    font                     font | null
    plane                    plane

kind "radial_dimension"
    arc_edges                [reference to an edge], the measured arc's
                             member edges
    arc                      curve | null, the measured arc
    leader_points            [point]
    diameter                 bool, a diameter (else a radius)
    text                     string, the text as reported, as above
    arrow                    scalar
    aligned                  bool
    font                     font | null
    plane                    plane
    leader_break_point       point

kind "section_plane"
    plane                    [a, b, c, d] numbers
    active                   bool
    name, symbol             string

kind "guide" (a construction line)
    point                    point, the position
    direction                point
    start, end               point | null (null for a line without that end)
    stipple                  scalar

kind "guide_point"
    point                    point
    anchor                   point | null, where it was measured from

kind "polyline"
    points                   [point]

REFERENCES
    An object written as the data that defines it, never as an id. "within"
    is the name of the definition whose entity list holds it, null for the
    root. Every reference has "kind" and "within", and:
        vertex             point
        edge               start, end
        face               outer: [point]
        curve              first_edge: [point, point]
        group, instance    definition, transform
        image              origin
        text               content, point (the anchor point, or null)
        dimension          start, end: point (the two anchor points)
        radial_dimension   leader_points: [point] ([] if not offered)
        section_plane      plane: [a, b, c, d]
        guide              point, direction
        guide_point        point
        polyline           points: [point] ([] if not offered)
    A layer, material, style, scene or definition is referred to by its
    name, a string.

ATTRIBUTES
    attributes is [dictionary], [] when there are none; SketchUp's own
    dictionaries are included.
    dictionary   {"name": string, "entries": {<key>: value},
                  "children": [dictionary]}, nested as deep as it goes
                 ("entries" and "children" may be listed as unavailable
                 under the kind "dictionary")
    value        {"type": T, "value": V} by the class the console returns:
                 "nil" null, "bool" bool, "int" int, "float" number,
                 "length" number, "text" string, "time" int (seconds since
                 1970 UTC), "point" point, "vector" point,
                 "transform" matrix, "array" [value]
                 Any other class goes into "errors".

CHECKS
    Shape as above; names that are referred to exist (not inside an image
    definition, whose material the model does not list); empty "errors";
    one script number; the scope against excluded.txt. Where
    corpus/model/<name>.json (the old dump) exists for a 2017 dump: edge
    endpoints, face outer loops and instance transforms are equal as
    multisets and entity counts agree by type, per definition (one the old
    dump elided: the count only; its elided root: nothing). For
    theater-2017: the counts of theater-2017-stats.txt over every
    placement.
"""

import argparse
import collections
import gzip
import hashlib
import json
import os
import re
import sys

SCHEMA = 2
GZ_OVER = 0
PIN_OVER = 5_000_000
TOTAL_WARN = 40_000_000
SCOPE_DIRS = (
    "2017", "3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016",
    "pairs/make2017", "pairs/make2017-older", "pairs/anchors",
)
SCOPE_FILES = ("third-party/theater-2017.skp",)
TOP_KEYS = (
    "truth", "source", "unavailable", "errors", "model", "layers",
    "materials", "styles", "scenes", "definitions", "entities",
)


def fields(text):
    """'a:point b:str' -> {'a': 'point', 'b': 'str'}."""
    return dict(item.split(":", 1) for item in text.split())


# Type specs: num int str bool scalar point color matrix nums2 ints2 nums4
# nums plane
# vec2list bag attrs; "@kind" a nested object; "ref" / "ref=a,b" a
# reference; "=a,b" one of these strings; "name=layer" a referred name;
# "[spec]" a list; "spec?" nullable.
_ENTITY = fields(
    "kind:str layer:name=layer hidden:bool material:name=material? "
    "casts_shadows:bool receives_shadows:bool attributes:attrs"
)


def entity(text, drop=()):
    out = {k: v for k, v in _ENTITY.items() if k not in drop}
    out.update(fields(text))
    return out


_PLACED = entity(
    "definition:name=definition name:str description:str transform:matrix locked:bool "
    "guid:str glued_to:ref?"
)

KINDS = {
    "model": fields(
        "title:str description:str guid:str units:bag camera:@camera "
        "rendering:bag shadows:bag axes:@axes animation:@animation "
        "active_layer:name=layer "
        "active_section_plane:ref=section_plane? "
        "selected_scene:name=scene? active_style:name=style? "
        "geo_location:bag? current_material:str? "
        "anti_aliased_textures:bool? text_defaults:@text_defaults? "
        "dimension_defaults:@dimension_defaults? attributes:attrs "
        "owner_attributes:@owner_attributes name:str tags:str "
        "georeferenced:bool datum:str? product_family:scalar? "
        "classifications:[str] named_options:bag? behavior:@behavior? "
        "active_path:[ref=group,instance]? "
        "styles_active_style:str? active_style_changed:bool "
        "model_attributes:attrs"
    ),
    "owner_attributes": fields(
        "rendering_options:attrs shadow_info:attrs axes:attrs "
        "materials:attrs layers:attrs definitions:attrs scenes:attrs "
        "styles:attrs"
    ),
    "camera": fields(
        "eye:point target:point up:point perspective:bool fov_deg:num? "
        "fov_is_height:bool? parallel_height:num? "
        "two_point_perspective:bool description:str aspect_ratio:num "
        "scale_2d:num offset_2d:point image_width:num focal_length:num "
        "is_2d:bool"
    ),
    "axes": fields("origin:point x:point y:point z:point"),
    "animation": fields(
        "transitions:bool transition_s:num delay_s:num loop_slideshow:bool"
    ),
    "text_defaults": fields(
        "font:@font? screen_font:@font? arrow:scalar leader:scalar "
        "leader_text_color:color screen_text_color:color"
    ),
    "dimension_defaults": fields(
        "font:@font? aligned:bool arrow:scalar text_position:scalar "
        "color:color highlight_non_associated:bool radius_prefix:bool "
        "hide_foreshortened:bool hide_small:bool"
    ),
    "font": fields(
        "family:str bold:bool italic:bool size_pt:int model_height:bool "
        "height:num"
    ),
    "layer": fields(
        "name:str visible:bool color:color page_behavior:int "
        "attributes:attrs"
    ),
    "material": fields(
        "name:str display_name:str color:color opacity:num "
        "colorize_type:int colorized:bool texture:@texture? "
        "attributes:attrs colorize_deltas:nums? material_type:int "
        "use_alpha:bool"
    ),
    "texture": fields(
        "file_name:file size:nums2 pixel_size:ints2 texture_average:color? "
        "attributes:attrs"
    ),
    "style": fields(
        "name:str description:str guid:str active:bool attributes:attrs"
    ),
    "scene": fields(
        "name:str description:str label:str saved:@saved camera:@camera? "
        "rendering:bag? shadows:bag? axes:@axes? style_name:name=style? "
        "hidden_layers:[name=layer] hidden_entities:[ref] "
        "active_section_planes:[ref=section_plane] transition_s:num "
        "delay_s:num in_animation:bool attributes:attrs "
        "owner_attributes:@owner_attributes"
    ),
    "saved": fields(
        "camera:bool rendering_options:bool style:bool shadow_info:bool "
        "axes:bool hidden:bool hidden_layers:bool section_planes:bool"
    ),
    "definition": fields(
        "name:str guid:str description:str kind:=component,group,image "
        "behavior:@behavior point:point? source_path:file attributes:attrs "
        "entities:[entity] internal:bool layer:name=layer? "
        "material:name=material? hidden:bool casts_shadows:bool "
        "receives_shadows:bool"
    ),
    "behavior": fields(
        "glues_to_surface:bool snap:scalar cuts_opening:bool "
        "always_faces_camera:bool shadows_face_sun:bool no_scale_mask:int "
        "attributes:attrs"
    ),
    "edge": entity(
        "start:point end:point soft:bool smooth:bool curve:@curve? "
        "vertex_attributes:attrs2"
    ),
    "curve": fields(
        "kind:=curve,arc first_edge:points2 member_count:int center:point? "
        "normal:point? x_axis:point? y_axis:point? radius:num? "
        "start_rad:num? end_rad:num? attributes:attrs is_polygon:bool"
    ),
    "face": entity(
        "outer:@loop holes:[@loop] normal:point "
        "front_material:name=material? back_material:name=material? "
        "area:num plane:plane glued_instances:[ref=group,instance,image] "
        "texture_projection_front:point? texture_projection_back:point?",
        drop=("material",),
    ),
    "loop": fields("points:[point] uv_front:uvs? uv_back:uvs? attributes:attrs"),
    "group": _PLACED,
    "instance": _PLACED,
    "image": entity(
        "definition:name=definition? file_name:file size:nums2 "
        "pixel_size:ints2 transform:matrix origin:point normal:point "
        "rotation:num"
    ),
    "text": entity(
        "content:str anchor:@text_anchor leader_offset:point? leader:scalar "
        "arrow:scalar screen_position:nums2? view_direction:point "
        "leader_hidden:bool font:@font? has_leader:bool line_weight:scalar"
    ),
    "anchor": fields(
        "point:point? attached:ref? path:[ref=group,instance]"
    ),
    "text_anchor": fields(
        "point:point? attached:ref? path:[ref=group,instance]"
    ),
    "dimension": entity(
        "start:@anchor end:@anchor offset_vector:point text:str "
        "text_position:scalar aligned_text_position:scalar aligned:bool "
        "arrow:scalar font:@font? plane:plane"
    ),
    "radial_dimension": entity(
        "arc_edges:[ref=edge] arc:@curve? leader_points:[point] "
        "diameter:bool text:str arrow:scalar aligned:bool "
        "font:@font? plane:plane leader_break_point:point"
    ),
    "section_plane": entity("plane:nums4 active:bool name:str symbol:str"),
    "guide": entity(
        "point:point direction:point start:point? end:point? stipple:scalar"
    ),
    "guide_point": entity("point:point anchor:point?"),
    "polyline": entity("points:[point]"),
    "dictionary": fields("name:str entries:entries children:[@dictionary]"),
}

ENTITY_KINDS = (
    "edge", "face", "group", "instance", "image", "text", "dimension",
    "radial_dimension", "section_plane", "guide", "guide_point", "polyline",
)
HAS_PID = frozenset(ENTITY_KINDS) | {
    "layer", "material", "style", "scene", "definition", "curve", "texture",
    "behavior", "loop",
}
OPTIONAL = {k: {"persistent_id": "int"} for k in HAS_PID}
OPTIONAL["edge"] = {"persistent_id": "int", "vertex_persistent_ids": "ints2"}

# Keys that cannot be declared unavailable: they identify an object, or a
# check below reads them. Every entity's "kind" is one too.
CORE = frozenset(
    "layer.name material.name style.name scene.name definition.name "
    "definition.kind definition.entities edge.start edge.end curve.kind "
    "curve.first_edge face.outer face.holes loop.points group.definition "
    "group.transform instance.definition instance.transform image.origin "
    "text.content anchor.point text_anchor.point dimension.start dimension.end "
    "section_plane.plane guide.point guide.direction guide_point.point "
    "dictionary.name".split()
) | {f"{kind}.kind" for kind in ENTITY_KINDS}

REF_KEYS = {
    "vertex": fields("point:point"),
    "edge": fields("start:point end:point"),
    "face": fields("outer:[point]"),
    "curve": fields("first_edge:points2"),
    "group": fields("definition:name=definition transform:matrix"),
    "instance": fields("definition:name=definition transform:matrix"),
    "image": fields("origin:point"),
    "text": fields("content:str point:point?"),
    "dimension": fields("start:point? end:point?"),
    "radial_dimension": fields("leader_points:[point]"),
    "section_plane": fields("plane:nums4"),
    "guide": fields("point:point direction:point"),
    "guide_point": fields("point:point"),
    "polyline": fields("points:[point]"),
}

NONFINITE = ("NaN", "Infinity", "-Infinity")
WINDOWS_PATH = re.compile(r"(?<![A-Za-z])[A-Za-z]:\\|\\\\[\w.$-]+\\|\\Users\\")


def is_int(v):
    return isinstance(v, int) and not isinstance(v, bool)


def is_num(v):
    return is_int(v) or isinstance(v, float) or v in NONFINITE


class Dump:
    """The shape check of one parsed dump."""

    def __init__(self, data):
        self.data = data
        self.fails = []
        self.unavailable = collections.defaultdict(set)
        self.names = {}
        self.textured = {}
        self.in_image = False

    def fail(self, where, text):
        self.fails.append(f"{where}: {text}")

    def run(self):
        d = self.data
        if not isinstance(d, dict):
            self.fail("dump", "not an object")
            return self.fails
        if tuple(d) != TOP_KEYS:
            self.fail("dump", f"top-level keys are {list(d)}, want {list(TOP_KEYS)}")
            if set(d) != set(TOP_KEYS):
                return self.fails
        self.truth(d["truth"])
        self.check(d["source"], "file", "source")
        self.read_unavailable(d["unavailable"])
        self.check(d["errors"], "[str]", "errors")
        if d["errors"]:
            self.fail("errors", f"not empty: {d['errors'][:3]}")
        self.collect_names()
        self.check(d["model"], "@model", "model")
        self.check(d["layers"], "[@layer]", "layers")
        self.check(d["materials"], "[@material]", "materials")
        self.check(d["styles"], "[@style]", "styles")
        self.check(d["scenes"], "[@scene]", "scenes")
        self.definitions(d["definitions"])
        self.check(d["entities"], "[entity]", "entities")
        return self.fails

    def truth(self, t):
        if not isinstance(t, dict) or set(t) != {"schema", "script", "sketchup"}:
            self.fail("truth", "keys must be schema, script, sketchup")
            return
        if not (is_int(t["schema"]) and t["schema"] == SCHEMA):
            self.fail("truth.schema", f"{t['schema']!r}, want {SCHEMA}")
        if not (is_int(t["script"]) and t["script"] >= 1):
            self.fail("truth.script", f"not a positive integer: {t['script']!r}")
        if not (isinstance(t["sketchup"], str) and t["sketchup"]):
            self.fail("truth.sketchup", "not a version string")

    def read_unavailable(self, items):
        if not isinstance(items, list):
            self.fail("unavailable", "not a list")
            return
        for item in items:
            kind, _, key = str(item).partition(".")
            if key not in KINDS.get(kind, {}) and key not in OPTIONAL.get(kind, {}):
                self.fail("unavailable", f"{item!r} names no key of the schema")
            elif item in CORE:
                self.fail("unavailable", f"{item!r} cannot be unavailable")
            else:
                self.unavailable[kind].add(key)

    def collect_names(self):
        for group, key in (("layer", "layers"), ("material", "materials"),
                           ("style", "styles"), ("scene", "scenes"),
                           ("definition", "definitions")):
            items = self.data[key] if isinstance(self.data[key], list) else []
            self.names[group] = {
                x["name"] for x in items
                if isinstance(x, dict) and isinstance(x.get("name"), str)
            }
        materials = self.data["materials"]
        for m in materials if isinstance(materials, list) else []:
            if isinstance(m, dict) and isinstance(m.get("name"), str) and "texture" in m:
                self.textured[m["name"]] = m["texture"] is not None

    def definitions(self, items):
        if not isinstance(items, list):
            self.fail("definitions", "not a list")
            return
        for i, item in enumerate(items):
            where = f"definitions[{i}]"
            if isinstance(item, dict):
                where = f"definitions[{item.get('name')!r}]"
                self.in_image = item.get("kind") == "image"
                for key in ("elided", "entity_count"):
                    if key in item:
                        self.fail(where, f"elided: has {key!r}")
            self.check(item, "@definition", where)
            self.in_image = False

    def obj(self, v, kind, where):
        if not isinstance(v, dict):
            self.fail(where, f"not an object ({kind})")
            return
        gone = self.unavailable.get(kind, set())
        want = {k: s for k, s in KINDS[kind].items() if k not in gone}
        optional = {k: s for k, s in OPTIONAL.get(kind, {}).items() if k not in gone}
        if kind == "owner_attributes" and where.startswith("scenes"):
            for name in ("materials", "layers", "definitions", "scenes", "styles"):
                want.pop(name, None)
        for key in want:
            if key not in v:
                self.fail(where, f"missing key {kind}.{key}")
        for key, value in v.items():
            spec = want.get(key) or optional.get(key)
            if spec is None:
                why = "declared unavailable" if key in gone else "unknown"
                self.fail(where, f"{why} key {kind}.{key}")
            else:
                self.check(value, spec, f"{where}.{key}")

    def entity(self, v, where):
        kind = v.get("kind") if isinstance(v, dict) else None
        if kind not in ENTITY_KINDS:
            self.fail(where, f"not an entity: kind {kind!r}")
            return
        self.obj(v, kind, where)
        if kind == "face":
            self.uvs(v, where)

    def uvs(self, face, where):
        holes = face.get("holes")
        loops = [face.get("outer")] + (holes if isinstance(holes, list) else [])
        for side, key in (("front", "uv_front"), ("back", "uv_back")):
            if f"{side}_material" not in face:
                continue
            material = face[f"{side}_material"]
            if material is None:
                textured = False
            elif isinstance(material, str) and material in self.textured:
                textured = self.textured[material]
            else:
                continue
            for loop in loops:
                if not isinstance(loop, dict) or key not in loop:
                    continue
                uv, points = loop[key], loop.get("points")
                if textured != (uv is not None):
                    self.fail(where, f"{key} {'missing' if textured else 'present'} "
                              f"for {side} material {material!r}")
                elif textured and (not isinstance(uv, list) or not isinstance(points, list)
                                   or len(uv) != len(points)):
                    self.fail(where, f"{key} does not have one pair per point")

    def reference(self, v, allowed, where):
        kind = v.get("kind") if isinstance(v, dict) else None
        if kind not in REF_KEYS or (allowed and kind not in allowed):
            self.fail(where, f"not a reference to {' or '.join(allowed) or 'an entity'}: {kind!r}")
            return
        want = dict(REF_KEYS[kind], kind="str", within="name=definition?")
        if set(v) != set(want):
            self.fail(where, f"{kind} reference keys are {sorted(v)}, want {sorted(want)}")
        for key, value in v.items():
            if key in want:
                self.check(value, want[key], f"{where}.{key}")

    def numbers(self, v, n, where, what):
        if not (isinstance(v, list) and len(v) == n and all(map(is_num, v))):
            self.fail(where, f"not {what}: {str(v)[:80]}")

    def check(self, v, spec, where):
        if spec.endswith("?"):
            if v is None:
                return
            spec = spec[:-1]
        if spec.startswith("["):
            if not isinstance(v, list):
                self.fail(where, "not a list")
                return
            for i, item in enumerate(v):
                self.check(item, spec[1:-1], f"{where}[{i}]")
        elif spec.startswith("@"):
            self.obj(v, spec[1:], where)
        elif spec == "entity":
            self.entity(v, where)
        elif spec == "ref" or spec.startswith("ref="):
            self.reference(v, spec[4:].split(",") if spec != "ref" else [], where)
        elif spec.startswith("="):
            if v not in spec[1:].split(","):
                self.fail(where, f"{v!r} is not one of {spec[1:]}")
        elif spec.startswith("name="):
            group = spec[5:]
            if not isinstance(v, str):
                self.fail(where, f"not a {group} name: {v!r}")
            elif v not in self.names.get(group, ()) and not self.in_image:
                self.fail(where, f"no {group} named {v!r}")
        elif spec == "str":
            if not isinstance(v, str):
                self.fail(where, f"not a string: {v!r}")
        elif spec == "file":
            if not isinstance(v, str):
                self.fail(where, f"not a string: {v!r}")
            elif "/" in v or "\\" in v:
                self.fail(where, f"holds a directory path: {v!r}")
        elif spec == "bool":
            if not isinstance(v, bool):
                self.fail(where, f"not a bool: {v!r}")
        elif spec == "int":
            if not is_int(v):
                self.fail(where, f"not an integer: {v!r}")
        elif spec == "num":
            if not is_num(v):
                self.fail(where, f"not a number: {v!r}")
        elif spec == "scalar":
            if not (is_int(v) or isinstance(v, str)):
                self.fail(where, f"not an integer or string: {v!r}")
        elif spec == "point":
            self.numbers(v, 3, where, "a point")
        elif spec == "nums2":
            self.numbers(v, 2, where, "two numbers")
        elif spec == "nums":
            if not (isinstance(v, list) and all(map(is_num, v))):
                self.fail(where, f"not numbers: {str(v)[:80]}")
        elif spec == "plane":
            if isinstance(v, list) and len(v) == 2:
                self.check(v, "[point]", where)
            else:
                self.numbers(v, 4, where, "a plane")
        elif spec == "nums4":
            self.numbers(v, 4, where, "four numbers")
        elif spec == "matrix":
            self.numbers(v, 16, where, "16 numbers")
        elif spec == "ints2":
            if not (isinstance(v, list) and len(v) == 2 and all(map(is_int, v))):
                self.fail(where, f"not two integers: {v!r}")
        elif spec == "color":
            if not (isinstance(v, list) and len(v) == 4
                    and all(is_int(x) and 0 <= x <= 255 for x in v)):
                self.fail(where, f"not an 8-bit [r, g, b, a]: {v!r}")
        elif spec == "points2":
            if isinstance(v, list) and len(v) == 2:
                self.check(v, "[point]", where)
            else:
                self.fail(where, "not two points")
        elif spec == "uvs":
            if not isinstance(v, list):
                self.fail(where, "not a list")
                return
            for i, pair in enumerate(v):
                self.numbers(pair, 2, f"{where}[{i}]", "a [u, v] pair")
        elif spec == "bag":
            self.bag(v, where)
        elif spec == "attrs":
            self.check(v, "[@dictionary]", where)
        elif spec == "attrs2":
            if isinstance(v, list) and len(v) == 2:
                self.check(v, "[attrs]", where)
            else:
                self.fail(where, "not one dictionary list per vertex")
        elif spec == "entries":
            if not isinstance(v, dict):
                self.fail(where, "not an object")
                return
            for key, value in v.items():
                self.value(value, f"{where}[{key!r}]")
        else:
            raise AssertionError(f"unknown spec {spec}")

    def bag(self, v, where):
        if not isinstance(v, dict) or not v:
            self.fail(where, "not a non-empty option object")
            return
        for key, x in v.items():
            ok = (x is None or isinstance(x, (bool, str)) or is_num(x)
                  or (isinstance(x, list) and len(x) in (3, 4) and all(map(is_num, x))))
            if not ok:
                self.fail(f"{where}[{key!r}]", f"not an option value: {str(x)[:80]}")

    def value(self, v, where):
        specs = {"bool": "bool", "int": "int", "float": "num", "length": "num",
                 "text": "str", "time": "int", "point": "point",
                 "vector": "point", "transform": "matrix"}
        if not (isinstance(v, dict) and set(v) == {"type", "value"}):
            self.fail(where, "not {type, value}")
            return
        t, x = v["type"], v["value"]
        if t == "nil":
            if x is not None:
                self.fail(where, "nil with a value")
        elif t == "array":
            if not isinstance(x, list):
                self.fail(where, "array is not a list")
                return
            for i, item in enumerate(x):
                self.value(item, f"{where}[{i}]")
        elif t in specs:
            self.check(x, specs[t], where)
        else:
            self.fail(where, f"unknown attribute type {t!r}")


def strings(v):
    """Every string of a JSON value, keys included."""
    stack = [v]
    while stack:
        v = stack.pop()
        if isinstance(v, str):
            yield v
        elif isinstance(v, dict):
            stack.extend(v)
            stack.extend(v.values())
        elif isinstance(v, list):
            stack.extend(v)


def no_duplicates(pairs):
    out = dict(pairs)
    if len(out) != len(pairs):
        twice = [k for k, n in collections.Counter(k for k, _ in pairs).items() if n > 1]
        raise ValueError(f"key twice in one object: {twice[:3]}")
    return out


def no_constant(name):
    raise ValueError(f"bare {name} is not JSON")


def parse(raw, packed):
    """(data, None) or (None, why)."""
    try:
        if packed:
            raw = gzip.decompress(raw)
        return json.loads(raw.decode("utf-8"), object_pairs_hook=no_duplicates,
                          parse_constant=no_constant), None
    except (OSError, ValueError, EOFError, RecursionError) as e:
        return None, f"unreadable: {e}"


# Comparison with the old dumps of corpus/model.

OLD_KINDS = {
    "Edge": "edge", "Face": "face", "Group": "group",
    "ComponentInstance": "instance", "ConstructionLine": "guide",
    "ConstructionPoint": "guide_point", "SectionPlane": "section_plane",
    "Text": "text", "DimensionLinear": "dimension",
    "DimensionRadial": "radial_dimension", "Image": "image",
    "Polyline3d": "polyline",
}


def freeze(v):
    return tuple(map(freeze, v)) if isinstance(v, list) else v


def ring(points):
    """A loop, whatever vertex it starts at."""
    p = freeze(points)
    return min((p[i:] + p[:i] for i in range(len(p))), key=repr, default=p)


def summary(entities, old):
    """The compared content of one entity list."""
    out = {"counts": collections.Counter(), "edges": collections.Counter(),
           "outer loops": collections.Counter(), "transforms": collections.Counter()}
    for e in entities:
        kind = OLD_KINDS.get(e["type"], e["type"]) if old else e["kind"]
        out["counts"][kind] += 1
        if kind == "edge":
            out["edges"][(freeze(e["start"]), freeze(e["end"]))] += 1
        elif kind == "face":
            out["outer loops"][ring(e["outer_loop"] if old else e["outer"]["points"])] += 1
        elif kind in ("group", "instance"):
            t = e["transformation" if old else "transform"]
            out["transforms"][freeze(t)] += 1
    return out


def difference(a, b):
    """What two summaries differ in, a the old one; [] when equal."""
    out = []
    for part in a:
        if a[part] != b[part]:
            lost, gained = a[part] - b[part], b[part] - a[part]
            out.append(f"{part}: old only {sum(lost.values())} (e.g. {str(next(iter(lost), ''))[:100]}), "
                       f"new only {sum(gained.values())} (e.g. {str(next(iter(gained), ''))[:100]})")
    return out


def compare_old(old, new):
    fails = []
    root = old["entities"]
    if isinstance(root, list):
        fails += [f"root against the old dump, {d}"
                  for d in difference(summary(root, True), summary(new["entities"], False))]
    waiting = collections.defaultdict(list)
    for d in new["definitions"]:
        waiting[d["name"]].append(d)

    def differs(was, now):
        if was.get("elided"):
            n = len(now["entities"])
            return [] if n == was["entity_count"] else [
                f"entity count {n}, old dump {was['entity_count']}"]
        return difference(summary(was["entities"], True), summary(now["entities"], False))

    unnamed = []
    for was in old["definitions"]:
        if waiting.get(was["name"]):
            now = waiting[was["name"]].pop(0)
            fails += [f"definition {was['name']!r} against the old dump, {d}"
                      for d in differs(was, now)]
        else:
            unnamed.append(was)
    # A name SketchUp assigns may change between runs: pair by content.
    left = [d for group in waiting.values() for d in group]
    for was in unnamed:
        for i, now in enumerate(left):
            if not differs(was, now):
                del left[i]
                break
        else:
            fails.append(f"definition {was['name']!r} of the old dump has no partner")
    fails += [f"definition {d['name']!r} is not in the old dump" for d in left]
    return fails


# Theater against SketchUp's statistics.

STAT_KINDS = {
    "Edges": ("edge",), "Faces": ("face",),
    "Component Instances": ("instance",), "Groups": ("group",),
    "Guides": ("guide",), "Guide Points": ("guide_point",),
    "Images": ("image",), "3d Polylines": ("polyline",),
    "Section Planes": ("section_plane",),
    "Dimensions": ("dimension", "radial_dimension"), "Text": ("text",),
}


def placed_counts(data):
    """Entities by kind over every placement, from the root."""
    lists = {d["name"]: d["entities"] for d in data["definitions"]}
    memo = {}

    def count(entities, above):
        out = collections.Counter()
        for e in entities:
            out[e["kind"]] += 1
            if e["kind"] in ("group", "instance"):
                name = e["definition"]
                if name in above:
                    raise ValueError(f"definition {name!r} places itself")
                if name not in memo:
                    memo[name] = count(lists[name], above | {name})
                out.update(memo[name])
        return out

    return count(data["entities"], frozenset())


def compare_stats(text, data):
    stats = {}
    for line in text.splitlines():
        name, _, value = line.partition("\t")
        if value.strip().isdigit():
            stats[name.strip()] = int(value)
    counts = placed_counts(data)
    got = {name: sum(counts[k] for k in kinds) for name, kinds in STAT_KINDS.items()}
    # the statistics leave out a component that no entity list places
    placed = {e["definition"]
              for entities in [data["entities"]] + [d["entities"] for d in data["definitions"]]
              for e in entities if e["kind"] in ("group", "instance")}
    got["Component Definitions"] = sum(
        d["kind"] == "component" and d["name"] in placed for d in data["definitions"])
    got["Layers"] = len(data["layers"])
    got["Materials"] = len(data["materials"])
    got["Styles"] = len(data["styles"])
    return [f"{name}: {n}, SketchUp's statistics say {stats[name]}"
            for name, n in got.items() if name in stats and n != stats[name]]


# The tree.

def scope(corpus):
    out = []
    for d in SCOPE_DIRS:
        path = os.path.join(corpus, d)
        if os.path.isdir(path):
            out += [f"{d}/{n}" for n in os.listdir(path)
                    if n.endswith(".skp") and not n.endswith("~.skp")
                    and os.path.isfile(os.path.join(path, n))]
    out += [f for f in SCOPE_FILES if os.path.isfile(os.path.join(corpus, f))]
    return sorted(out)


def read_lines(path):
    if not os.path.isfile(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [line.strip() for line in f
                if line.strip() and not line.lstrip().startswith("#")]


def split_excluded(line, in_scope):
    """(path, reason); a path with spaces is matched against the scope."""
    for path in sorted(in_scope, key=len, reverse=True):
        if line.startswith(path + " ") or line == path:
            return path, line[len(path):].strip()
    path, _, reason = line.partition(" ")
    return path, reason.strip()


class Tree:
    def __init__(self, truth, partial):
        self.truth = os.path.abspath(truth)
        self.corpus = os.path.dirname(self.truth)
        self.partial = partial
        self.fails = []
        self.scripts = collections.defaultdict(list)

    def fail(self, where, text):
        self.fails.append(f"{where}: {text}")

    def walk(self):
        """{'<dir>/<name>': [file names relative to the truth dir]}."""
        found = collections.defaultdict(list)
        for base, dirs, names in os.walk(self.truth):
            dirs.sort()
            for name in sorted(names):
                rel = os.path.relpath(os.path.join(base, name), self.truth)
                rel = rel.replace(os.sep, "/")
                if rel in ("excluded.txt", "pinned.sha256", "README.md") or name == ".DS_Store":
                    continue
                stem = re.sub(r"\.json(\.gz)?$", "", rel)
                if stem == rel:
                    self.fail(rel, "not a dump")
                else:
                    found[stem].append(rel)
        return found

    def check_dump(self, rel, raw, stem):
        packed = rel.endswith(".gz")
        data, why = parse(raw, packed)
        if why:
            self.fail(rel, why)
            return
        dump = Dump(data)
        fails = dump.run()
        for s in strings(data):
            if "/Users/" in s or WINDOWS_PATH.search(s):
                fails.append(f"holds a directory path: {s[:100]!r}")
                break
        for text in fails[:20]:
            self.fail(rel, text)
        if len(fails) > 20:
            self.fail(rel, f"and {len(fails) - 20} more")
        if not isinstance(data, dict):
            return
        truth = data.get("truth")
        if isinstance(truth, dict):
            self.scripts[repr(truth.get("script"))].append(rel)
        name = stem.rsplit("/", 1)[-1]
        if data.get("source") != name + ".skp":
            self.fail(rel, f"source is {data.get('source')!r}, want {name + '.skp'!r}")
        if fails:
            return
        folder = stem.rsplit("/", 1)[0]
        old = os.path.join(self.corpus, "model", name + ".json")
        if folder == "2017" and name != "attr-nested" and os.path.isfile(old):
            try:
                with open(old, encoding="utf-8") as f:
                    for text in compare_old(json.load(f), data)[:10]:
                        self.fail(rel, text)
            except (KeyError, TypeError, ValueError) as e:
                self.fail(rel, f"cannot compare with the old dump: {e!r}")
        if stem == "third-party/theater-2017":
            stats = os.path.join(self.corpus, "third-party", "theater-2017-stats.txt")
            if not os.path.isfile(stats):
                self.fail(rel, "theater-2017-stats.txt is missing")
                return
            with open(stats, encoding="utf-8") as f:
                try:
                    for text in compare_stats(f.read(), data):
                        self.fail(rel, text)
                except (KeyError, ValueError, RecursionError) as e:
                    self.fail(rel, f"cannot count: {e}")

    def run(self):
        if not os.path.isdir(self.truth):
            self.fail(self.truth, "no such directory")
            return 0, 0, 0
        in_scope = scope(self.corpus)
        if not in_scope:
            self.fail(self.corpus, "no .skp file in scope")
        stems = {p[:-len(".skp")]: p for p in in_scope}
        excluded = {}
        for line in read_lines(os.path.join(self.truth, "excluded.txt")):
            path, reason = split_excluded(line, in_scope)
            if not reason:
                self.fail("excluded.txt", f"no reason: {line!r}")
            if path not in in_scope:
                self.fail("excluded.txt", f"not in scope: {path!r}")
            if path in excluded:
                self.fail("excluded.txt", f"listed twice: {path!r}")
            excluded[path] = reason

        present, total = set(), 0
        for stem, files in sorted(self.walk().items()):
            if stem not in stems:
                self.fail(files[0], "no file in scope has this dump")
            present.add(stem)
            for rel in files:
                with open(os.path.join(self.truth, rel), "rb") as f:
                    raw = f.read()
                total += len(raw)
                if rel.endswith(".json") and len(raw) > GZ_OVER:
                    self.fail(rel, f"{len(raw)} bytes: store it as .json.gz")
                if rel.endswith(".gz"):
                    if raw[4:8] != b"\0\0\0\0":
                        self.fail(rel, "gzip time stamp is not 0")
                    if len(raw) > PIN_OVER:
                        self.fail(rel, f"{len(raw)} bytes: pin it, do not commit it")
                self.check_dump(rel, raw, stem)

        pinned = 0
        extern = os.environ.get("SKPWRIGHT_TRUTH_DIR")
        for line in read_lines(os.path.join(self.truth, "pinned.sha256")):
            m = re.fullmatch(r"([0-9a-f]{64})\s+\*?(.+?)\.json\.gz", line)
            if not m:
                self.fail("pinned.sha256", f"bad line: {line!r}")
                continue
            digest, stem = m[1], m[2]
            rel = stem + ".json.gz"
            if stem not in stems:
                self.fail("pinned.sha256", f"no file in scope has {rel}")
            if stem in present:
                self.fail("pinned.sha256", f"{rel} is also committed or listed twice")
                continue
            present.add(stem)
            pinned += 1
            path = os.path.join(extern, rel) if extern else None
            if not path or not os.path.isfile(path):
                print(f"pinned, not checked: {rel}")
                continue
            with open(path, "rb") as f:
                raw = f.read()
            if hashlib.sha256(raw).hexdigest() != digest:
                self.fail(rel, "hash differs from pinned.sha256")
            self.check_dump(rel, raw, stem)

        for stem, path in sorted(stems.items()):
            if stem in present and path in excluded:
                self.fail("excluded.txt", f"{path} has a dump")
            elif stem not in present and path not in excluded and not self.partial:
                self.fail(path, "no dump and not in excluded.txt")

        if len(self.scripts) > 1:
            for script, files in sorted(self.scripts.items()):
                self.fail("script number", f"{script} in {len(files)} dumps, e.g. {files[0]}")
        return len(present), pinned, total


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Check the SketchUp dumps under corpus/truth. The module "
        "docstring holds the schema. Writes nothing.")
    parser.add_argument("truth", nargs="?", help="the dumps directory, corpus/truth")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--partial", action="store_true",
                      help="allow files in scope that have no dump yet")
    mode.add_argument("--list-scope", action="store_true",
                      help="print the files in scope, corpus-relative, and exit")
    args = parser.parse_args(argv)
    if args.list_scope:
        if args.truth:
            corpus = os.path.dirname(os.path.abspath(args.truth))
        else:
            here = os.path.dirname(os.path.abspath(__file__))
            corpus = os.path.join(os.path.dirname(here), "corpus")
        files = scope(corpus)
        print("\n".join(files))
        return 0 if files else 1
    if not args.truth:
        parser.error("the truth directory is required")

    tree = Tree(args.truth, args.partial)
    dumps, pinned, total = tree.run()
    for text in tree.fails:
        print(f"FAIL {text}")
    if total > TOTAL_WARN:
        print(f"warning: committed dumps are {total} bytes, over {TOTAL_WARN}")
    script = ", ".join(sorted(tree.scripts)) or "none"
    print(f"{dumps} dumps ({pinned} pinned), {total} bytes, script {script}, "
          f"{len(tree.fails)} failures" + (" (partial)" if args.partial else ""))
    return 1 if tree.fails else 0


if __name__ == "__main__":
    sys.exit(main())
