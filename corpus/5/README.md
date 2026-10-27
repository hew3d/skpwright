# corpus/5 — SketchUp release 5 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 5 (header version
`{5.0.1}`), in the same session as the same-name files in
[`../3/`](../3/) through [`../8/`](../8/) and [`../2013/`](../2013/).
Save-copy assigns each copy a fresh model GUID. The version map lists 51
classes; against release 6 it lacks `CBackgroundImage`, `CSkpStyle`,
`CSkpStyleManager` and `CWatermarkManager`, and ten schema numbers are
lower. The object streams of `box.skp` first differ 8 bytes after the
version map, at 0x6bd in this release and 0x751 in release 6; every file
reads whole through the shared grammar and writes back byte for byte,
and reads to the content of its 2013 save (spec §14.4 lists the rules).
The ground truth in [`../model/`](../model/) describes the 2017
original; the content this release does not hold (styles, matched
photos, screen text, the dimension font fields) reads as the default
document's, no `dynamic_attributes` dictionary is written, and the
camera's aspect ratio is 0. `match-photo.skp` holds no more PNG
signatures than `box.skp` here.
