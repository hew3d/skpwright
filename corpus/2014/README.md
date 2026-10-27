# corpus/2014 — SketchUp 2014 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for the 2014 format (header version
`{14.0.1}`), in the same session as the same-name file in
[`../2015/`](../2015/). Against that twin each file differs only in the
version string, the model GUID (save-copy assigns a fresh one), in a few
models the header save seed, and the `CArcCurve` schema number in the
version map (2 here, 3 in 2015; sizes are equal); this was measured on
such pairs for every 2017 file. The ground truth in [`../model/`](../model/) describes
the model and serves every year. Spec §14 has the offsets. The shared grammar reads and writes every file
byte for byte.
