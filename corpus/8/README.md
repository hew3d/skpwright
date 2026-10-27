# corpus/8 — SketchUp release 8 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for release 8 (header version
`{8.0.1}`). Each file was written in the same session as the same-name
file saved in the 2013 format and in releases 3 to 7
([`../7/`](../7/)); the deltas below were measured on such pairs for
every 2017 file. Against the 2013 twin the only differences are the
version string, the fresh model GUID, the save seed in the header and
the `CArcCurve` schema number in the version map (1 here, 2 in 2013);
the bodies are equal. Every file reads whole through the shared grammar (the 2013 layout) and
writes back byte for byte. Reopened in SketchUp, every file describes
the model of its 2017 original (see [`../model/`](../model/)) to the last
digit of two scene up-vectors. Spec §14.4 has the offsets and what was
checked.
