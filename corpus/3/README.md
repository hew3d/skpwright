# corpus/3 — SketchUp release 3 twins

The checkpoint set ([`../README.md`](../README.md)): nine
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
differ at 0xd1f in this release and 0xdeb in release 4; the body layouts
are undecoded, so the set serves container identification and the
version-map record. The ground truth in [`../model/`](../model/)
describes the 2017 original; which of its features a release this old
keeps is not checked beyond the byte probes in spec §14
(`match-photo.skp` holds no more PNG signatures than `box.skp` here).
Spec §14 lists the map differences with offsets.
