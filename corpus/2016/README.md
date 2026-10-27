# corpus/2016 — SketchUp 2016 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names. Each was opened in SketchUp
Make 2017 (17.3.116) and written with its save-copy option for the 2016
format (header version `{16.0.1}`). The model each file describes is
the 2017 original's, so the ground truth in [`../model/`](../model/)
(`.dae`, `.json`) serves both. The purpose of each model is in
[`../2017/README.md`](../2017/README.md).

Every file was written in the same session as its same-name file in the
2015 and 2017 formats (the 2017 saves are not committed), so a byte diff
of twins is free of the camera and clock noise that separate-session
saves carry. Save-copy assigns each copy a fresh model GUID.

## What the set pins down

Measured on same-session pairs of every 2017 file (92): the version map
differs in exactly two schema numbers (`CEntity` 3 → 5, `CSketchUpModel`
25 → 26); the 2017 file adds 8 bytes after the version map, a presence
mask (and pid) to every entity preamble and to every `CLayer`, one byte
to each of ten constant runs (the two zero runs of every entity
container, the runs after the thumbnail, the definition point, the axes,
the dimension defaults, before the scene list, the font list, the style
list and the anti-aliased-textures byte), and one byte to every textured
material; the display-settings f64 differs (0.5, 0.65). No hunk falls
outside these. One file, `box.skp`, shows every rule but the texture
byte (`annotation-order.skp`) and the scene-list run (`match-photo.skp`);
the others add only counts and the larger pid masks (`06`, `07`), which
is why the checkpoint set suffices here. Spec §14 (R1 to R4) has the
offsets.

`../2015/` holds the 2015 saves of the same set; they differ from these
only in the version string, the GUID and `CSketchUpModel` schema 24 → 25.
