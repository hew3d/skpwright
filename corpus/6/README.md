# corpus/6 — SketchUp release 6 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 6 (header version
`{6.0.1}`), in the same session as the same-name files in
[`../3/`](../3/) through [`../8/`](../8/) and [`../2013/`](../2013/).
Save-copy assigns each copy a fresh model GUID. The version map lists
the 55 classes of releases 7 and 8; against release 7 five schema
numbers differ (`CAttributeNamed`, `CBackgroundImage`,
`CComponentBehavior`, `CRenderingOptions`, `CSketchUpModel`), and the
object streams of `box.skp` first differ at 0xe86 in both files. Every
file reads whole through the shared grammar and writes back byte for
byte, and reads to the content of its 2013 save (spec §14.4 lists the
rules). The ground truth in [`../model/`](../model/) describes the 2017
original; this release stores no preview image, `ModelProperties`
dictionary or view watermarks, and writes no `dynamic_attributes`
dictionary. `corpus/6/match-photo.skp` holds the first
`CBackgroundImage` (one PNG signature more than `box.skp`, none more in
releases 3 to 5), whose current-view pointer sits before the style list
(spec §4).
