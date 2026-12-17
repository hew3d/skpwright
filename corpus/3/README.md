# corpus/3 — SketchUp release 3 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 3 (header version
`{3.0.1}`), in the same session as the same-name files in
[`../4/`](../4/) through [`../8/`](../8/) and [`../2013/`](../2013/).
Save-copy assigns each copy a fresh model GUID. The header has the shape
of release 8's (GUID at 0x32, `CVersionMap` at 0x50); the version map
lists 45 classes, the fewest of any release in the corpus: against
release 4 it lacks `CAttribute`, `CAttributeContainer`,
`CAttributeNamed`, `CCamera`, `CFaceTextureCoords` and `CPageList`, and
nine schema numbers are lower. The object streams of `box.skp` first
differ at 0xd1f in this release and 0xdeb in release 4. Every file reads
whole through the shared grammar and writes back byte for byte, and
reads to the content of its 2013 save (spec §14.4 lists the rules, a dozen of
them release 3's own: no attribute classes, no `CCamera` object, curve
end pointers, a 13-byte shadow record, and so on). The ground truth in
[`../model/`](../model/) describes the 2017 original; the content this
release does not hold reads as the default document's (spec §14.4), no
scene keeps a hidden layer, and the camera's aspect ratio is 0.

`attr-nested.skp` is an eleventh file, outside the checkpoint set:
[`../2017/attr-nested.skp`](../2017/attr-nested.skp) written by
SketchUp Make 2017 (17.3.116) with the same save-copy option, in a later
session. It is here for its 88 curves, eight of them open curves whose
edges run both ways (spec §14.4, `curve_has_ends`). Release 3 stores no
attributes, so the file holds none of the original's dictionaries. It
reads whole, writes back byte for byte and reads to the content of its
2017 original under the allowances the ten files get. No other release
directory holds a save of this model.
