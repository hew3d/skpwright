# corpus/4 — SketchUp release 4 twins

The checkpoint set ([`../README.md`](../README.md)): nine
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 4 (header version
`{4.0.1}`), in the same session as the same-name files in
[`../3/`](../3/), [`../5/`](../5/) through [`../8/`](../8/) and
[`../2013/`](../2013/). Save-copy assigns each copy a fresh model GUID.
The version map lists 51 classes; against release 5 the maps list the
same classes and three schema numbers differ (`CComponentInstance`,
`CDrawingElement`, `CRenderingOptions`), and the object streams of
`box.skp` first differ at 0xec6 in both files. The body layouts are
undecoded, so the set serves container identification and the
version-map record. The ground truth in [`../model/`](../model/)
describes the 2017 original; which of its features a release this old
keeps is not checked beyond the byte probes in spec §14
(`match-photo.skp` holds no more PNG signatures than `box.skp` here).
Spec §14 lists the map differences with offsets.
