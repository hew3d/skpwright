# corpus/4 — SketchUp release 4 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 4 (header version
`{4.0.1}`), in the same session as the same-name files in
[`../3/`](../3/), [`../5/`](../5/) through [`../8/`](../8/) and
[`../2013/`](../2013/). Save-copy assigns each copy a fresh model GUID.
The version map lists 51 classes; against release 5 the maps list the
same classes and three schema numbers differ (`CComponentInstance`,
`CDrawingElement`, `CRenderingOptions`), and the object streams of
`box.skp` first differ at 0xec6 in both files. Every file reads
whole through the shared grammar and writes back byte for byte, and
reads to the content of its 2013 save (spec §14.4 lists the rules). The
ground truth in [`../model/`](../model/) describes the 2017 original;
the content this release does not hold (styles, matched photos, the
preview image) reads as the default document's, no
`dynamic_attributes` dictionary is written, and the camera's aspect
ratio is 0.
