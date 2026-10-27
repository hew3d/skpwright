# corpus/7 — SketchUp release 7 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 7 (header version
`{7.0.1}`), in the same session as the same-name files in
[`../3/`](../3/) through [`../8/`](../8/) and [`../2013/`](../2013/).
Save-copy assigns each copy a fresh model GUID. The version map lists
the 55 classes of release 8 and differs from it in three schema numbers
(`CBackgroundImage` 9, `CRenderingOptions` 35, `CViewPage` 11; 10, 36
and 12 in release 8); the object streams of `box.skp` first differ at
0x2216 in both files, and this one is 19 bytes shorter than
[`../8/box.skp`](../8/box.skp). Every file reads whole through the
shared grammar and writes back byte for byte, and reads to the content
of its 2013 save; against release 8 it lacks the scene thumbnails, the
last 19 bytes of each display-settings block and 4 bytes of the matched
photo's zero run (spec §14.4). The ground truth in
[`../model/`](../model/) describes the 2017 original.
