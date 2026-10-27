# corpus/2013 — SketchUp 2013 twins

The checkpoint set ([`../README.md`](../README.md)): ten
[`../2017/`](../2017/) models, same names, written by SketchUp Make 2017
(17.3.116) with its save-copy option for the 2013 format (header version
`{13.0.1}`), in the same session as the same-name file in
[`../2014/`](../2014/). Against that twin each file lacks the
2014 classification-schema list (the last object of the file) and the
16-byte instance GUIDs, and carries different schema numbers; spec §14
lists them with offsets. The shared grammar reads and writes every file
byte for byte. Save-copy assigns each copy a fresh
model GUID. The ground truth in [`../model/`](../model/) describes the
model and serves every year.
