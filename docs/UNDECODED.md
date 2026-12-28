# Undecoded ledger

This ledger lists every value Skpwright reads from a `.skp` file without knowing what it means. It is generated from the tables the readers and writers use, so a row exists for each value the code handles this way and for no other. Files, occurrences and distinct values are counted over the corpus.

The first word of a row and the words of its remark say what happens to the value. A row marked "opaque", "carried" or "field" is a value the model holds for the file and writes back. A row marked "constant" or "flag bits" is a value the writers write as a constant, and its remark gives one of two outcomes. "Kept while its owner is as read": a file that holds another value keeps it through a write to the same container while its owner is unchanged, and a write that cannot keep it says so in a note (`docs/WRITING.md`). "Reported as lost": the value is one the writer does not keep (`docs/WRITING.md`), so another value there is reported when the file is read. "Another value in N files" counts the corpus files that differ from the constant.

The ledger leaves out the bytes that neither the model nor the file decides:

- the fields of the ZIP local and central headers, and the order of the archive entries;
- the header's magic and version strings;
- meta `0x6f`, `0x76` and `0x77`, `0x70` where it is the one the build table gives, and every other value the build table sets for the target release;
- the prefix and indentation of a dictionary's XML;
- the style items written for every style, and item 7010;
- a value the writer adds where a file has none;
- a stream field whose value follows from the release;
- the persistent ids of the stream container's ancillary objects, written as 0;
- the saved path a stream file stores as its document name.

A row whose counts are all 0 is a value the code handles and no corpus file holds.

| Row | Files | Occurrences | Distinct values | Examples | Remark |
|---|---|---|---|---|---|
| opaque DefinitionLayer | 30 | 2589 | 3 | 2013/annotation-order.skp, 2014/annotation-order.skp | a definition's own layer list, its ids and a null active layer included: known content, unused by SketchUp, dropped by its own conversion |
| opaque DefinitionMiddle | 0 | 0 | 0 | - | the bytes of `Def17.mid` not as written (§7.1) |
| opaque EdgeWithoutVertices | 0 | 0 | 0 | - | an edge without vertices (§6.2), which the model does not list |
| opaque GuideTail | 1 | 1 | 1 | 2018/annotation-order.skp | the bytes after a guide line's bounds (§10.3) |
| opaque LoopConvex | 17 | 406 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | a loop's convexity byte, where not as written (§6.3) |
| opaque LoopUses | 0 | 0 | 0 | - | a loop's edge uses, where their edges or direction bytes do not follow from its vertices (§6.3) |
| opaque SpaceDefinitions | 0 | 0 | 0 | - | the definition list of a definition's own space (§7.1), kept while the definition is as read, without a definition the model no longer holds |
| opaque SpaceMaterial | 0 | 0 | 0 | - | the material that the drawing base of a definition's space names (§5.1), kept while the definition is as read and the model holds the material |
| opaque StyleItems | 2 | 2 | 2 | 2017/style-sketchy.skp, pairs/probe/style-f32-8.skp | a saved style's items, where not as written (§10.8) |
| opaque UnlistedEdges | 0 | 0 | 0 | - | the edges of a container that no entity list names, stored only in a face's edge uses (§5.3) |
| carried CameraByte | 1 | 31 | 1 | third-party/theater-2026.skp | `0x34ce` of a camera (§16.9) |
| carried MetaString | 1 | 2 | 2 | 2024/startup_seed.skp | meta `0x6a`, `0x6b`, `0x6c`, `0x6e` (§16.1) |
| carried DisplayRecord | 1 | 2 | 2 | 2024/startup_seed.skp | display records `0x7384`, `0x7387` with a byte other than 0 (candidate) |
| carried FileLevelRecord | 0 | 0 | 0 | - | a file-level record the catalogue does not hold |
| carried ArchiveEntry | 0 | 0 | 0 | - | an archive entry the catalogue does not hold |
| scene thumbnail flag | 28 | 28 | 1 | 2013/match-photo.skp, 2014/match-photo.skp | the thumbnail flag of a scene other than 1, kept while the scene's name and thumbnail are as read (§10.10, §16.15, candidate) |
| record 0x5fc5 | 1 | 1 | 1 | 2022/v_slot_RPI_mount.skp | a dimension-defaults word other than the written one (§16.13) |
| record 0x55fe | 10 | 13 | 1 | 2024/formulas.skp, 2027/h-text-attached.skp | a text's `0x55fe` other than `0x55fc` implies (§16.13) |
| record 0x55ff | 1 | 4 | 1 | 2024/formulas.skp | a text without the empty record `0x55ff` (§16.13) |
| face bit 0x40 | 18 | 36 | 1 | 2027/g-def-thumbcam.skp, 2027/g-group-hatch.skp | bit `0x40` of a face's `0x07d3` in the 2021+ container |
| unread value | 0 | 0 | 0 | - | an attribute value of a type not taken, read as nil and dropped |
| stream option pair | 1 | 8 | 8 | 2017/print-scale.skp | a pair of a stream option set other than the page, slideshow and units sets (§10.5) |
| early display block | 0 | 0 | 0 | - | the 179-byte display blocks and inventory of an early build of release 7 (§14, candidate) |
| camera up as read | 0 | 0 | 0 | - | a camera of a stream file whose up vector leans into its line of sight (§10.6) |
| stream scene word | 0 | 0 | 0 | - | the saved word of a scene of 2018 to 2020 that is not the one the writer derives (§10.10) |
| current style identity | 0 | 0 | 0 | - | the name, GUID or strokes of a stream file's current style where they are not the active style's (§10.8) |
| shared definition id | 0 | 0 | 0 | - | the persistent id of a stream file's definition that an entity or an earlier object holds too (§7.1) |
| active section place | 0 | 0 | 0 | - | the place of an active section plane without a persistent id in a stream file's entity list (§10.3) |
| meta 0x70 | 3 | 3 | 1 | 2027/rev-r74-0-box.skp, 2027/rev-r74-17-hatch.skp | meta `0x70` other than the build table's for the file's build, or of a build with no row: undecoded, kept as read at the file's own build (§16.27) |
| style item set | 0 | 0 | 0 | - | a style document of a 2021+ file that lacks an item every save of its build holds, or holds one none does: described, the set kept while the style is as read, at the file's own build (§16.14) |
| option set order | 0 | 0 | 0 | - | other option sets, or another order of them, than the writer gives a new file: described, kept while the options are as read, at the file's own release or build (§10.5, §16.12) |
| 8-bit strings | 0 | 0 | 0 | - | the 8-bit string form of a release 3 file (§2, candidate), written back at the file's own release while every character fits a byte |
| container without 0x139e | 0 | 0 | 0 | - | an entity container of a 2021+ file that lacks the empty record `0x139e` its build's saves hold: undecoded, left out at the file's own build while the definition is as read (§16.27) |
| definition without 0x1585 | 0 | 0 | 0 | - | a definition of a 2021+ file without the record of its preview: described, left out at the file's own build while the definition is as read (§16.5) |
| dimension without 0x59da | 0 | 0 | 0 | - | a dimension of a 2021+ file that names no font: described, left out at the file's own build while the dimension is as read (§16.13) |
| field Definition::flag | 93 | 1202 | 1 | 2013/annotation-order.skp, 2013/instance-scaled.skp | a definition with its flag clear |
| field GuidePoint::flag | 9 | 10 | 1 | 2021/Clip2040_v1.skp, 2025/genuine_annotations_2025.skp | a guide point's byte other than 1 |
| field Dimension::undecoded | 1 | 1 | 1 | 2021/Clip2040_v1.skp | a linear dimension's f64 other than 0 |
| field PageEnvironment::flags | 2 | 2 | 1 | 2027/g-page-env.skp, 2027/k-page-env-only.skp | a scene's `flag_a` or `flag_b` set |
| field Camera::undecoded | 3 | 6 | 1 | 2024/formulas.skp, 2025/genuine_scenes_2025.skp | two f64 other than 1 and 1000, or than 0 and 0 in a thumbnail camera (§16.9) |
| field Behavior::extra | 17 | 17 | 2 | 2013/annotation-order.skp, 2014/annotation-order.skp | a definition's word after its behavior, other than 0 (§16.5) |
| field Definition::point_m | 4 | 49 | 10 | 2017/house-plus.skp, 2017/house.skp | a definition's point other than zero (§7.1) |
| field Dictionary::flag | 760 | 1596 | 1 | 2013/annotation-order.skp, 2013/box.skp | a dictionary's flag other than 0 |
| field SaveEntry::build | 124 | 243 | 6 | 2025/SU_File.skp, 2025/attribute_bool_time_2025.skp | the number `0xcd` of a save-history entry of a desktop build, kept as read when written at that build (§16.27) |
| constant 0x01f4/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x01f4/0x020a | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `6d6574612f6d6574612e646174`; kept while its owner is as read; another value in 0 files |
| constant 0x01f4/0x020f | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x01f4/0x0214 | 401 | 401 | 1 | 2026/animation.skp, 2026/annotation-order.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x01f9/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x1770/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x1771/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x1388/0x139e | 422 | 2309 | 1 | 2021/Clip2040_v1.skp, 2021/tool_holder_4.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x13ec/0x1388/0x139f | 6 | 6 | 1 | 2027/proc-copyalong-corners.skp, 2027/proc-copyalong-entire.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x01f6/0x1388/0x07d0/0x07d3 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `06`; kept while its owner is as read; another value in 0 files |
| constant 0x157c/0x1388/0x07d0/0x07d3 | 411 | 1891 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `06`; kept while its owner is as read; another value in 0 files |
| constant 0x13ec/0x1388/0x07d0/0x07d3 | 6 | 6 | 1 | 2027/proc-copyalong-corners.skp, 2027/proc-copyalong-entire.skp | `06`; kept while its owner is as read; another value in 0 files |
| constant 0x4650/0x07d0/0x07d3 | 426 | 476 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `06`; kept while its owner is as read; another value in 0 files |
| constant 0x7530/0x07d0/0x07d3 | 4 | 5 | 1 | 2027/h-snap.skp, 2027/j-snap-skew.skp | `06`; kept while its owner is as read; another value in 0 files |
| constant 0x34bc/0x34c6 | 426 | 2361 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x34bc/0x34c7 | 426 | 2361 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x34bc/0x34c8 | 426 | 2361 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x55f0/0x55f6 | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x55f0/0x55f8 | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x55f0/0x55fb | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | `01000000`; kept while its owner is as read; another value in 0 files |
| constant 0x55f0/0x55ff | 46 | 78 | 1 | 2025/genuine_annotations_2025.skp, 2026/annotation-order.skp | `empty`; another value is reported as lost; another value in 0 files |
| constant 0x4a38/0x4a3a | 407 | 41651 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x4076/0x4077 | 426 | 5112 | 12 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | by position; kept while its owner is as read; another value in 0 files |
| constant 0x4076/0x4078 | 426 | 5112 | 12 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | by position; kept while its owner is as read; another value in 0 files |
| constant 0x4076/0x4079 | 426 | 5112 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `000000000000f03f`; kept while its owner is as read; another value in 0 files |
| constant 0x4076/0x407a | 426 | 5112 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `000000000000f03f`; kept while its owner is as read; another value in 0 files |
| constant 0x4076/0x407c | 426 | 5112 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant line style list length | 471 | 471 | 2 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant line style list order | 471 | 471 | 2 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant 0x3c8f/0x32c8/0x32ca | 426 | 620 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x32c8/0x32cb | 426 | 1352 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x32c8/0x32ca | 411 | 732 | 2 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant 0x3c8f/0x32c8/0x05dc/0x05dd | 0 | 0 | 0 | - | no record; another value is reported as lost; another value in 0 files; no committed file; synthetic test only |
| constant 0x3c8f/0x32c8/0x32cd | 0 | 0 | 0 | - | no record; another value is reported as lost; another value in 0 files; no committed file; synthetic test only |
| constant 0x3c8f/0x32c8/0x32cf | 0 | 0 | 0 | - | no record; another value is reported as lost; another value in 0 files; no committed file; synthetic test only |
| constant 0x3a9b/0x3e80/0x3e81 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x3a9b/0x3e80/0x3e82 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x3a9b/0x3e80/0x3e84 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty`; another value is reported as lost; another value in 0 files |
| constant 0x3a9b/0x3e80/0x3e85 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x57e4/0x57e8 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01000000`; kept while its owner is as read; another value in 0 files |
| constant 0x57e4/0x57e9 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x57e4/0x57eb | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fb7 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fb8 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `05000000`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fb9 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0a000000`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fba | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01000000`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fbc | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0a000000`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fbe | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `ff0000ff`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fc1 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `333333333333e33f`; kept while its owner is as read; another value in 0 files |
| constant 0x5fb4/0x5fc3 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0000000000002440`; kept while its owner is as read; another value in 0 files |
| constant 0x2ee0/0x2ee2 | 287 | 303 | 1 | 2021/tool_holder_4.skp, 2022/minecraft_torch.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x2af8/0x2afa | 1 | 1 | 1 | 2026/match-photo.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x2af8/0x2afe | 1 | 1 | 1 | 2026/match-photo.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x2904/0x2906 | 1 | 1 | 1 | 2026/match-photo.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x2904/0x2909 | 1 | 1 | 1 | 2026/match-photo.skp | `000000000000000000000000000000000000000000000000`; kept while its owner is as read; another value in 0 files |
| constant 0x2904/0x290a | 1 | 1 | 1 | 2026/match-photo.skp | `0000000000000000`; kept while its owner is as read; another value in 0 files |
| constant 0x2904/0x290b | 1 | 1 | 1 | 2026/match-photo.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x715b/0x7b11 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x715b/0x7b12 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `0000803f`; kept while its owner is as read; another value in 0 files |
| constant 0x715b/0x7b13 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `0000803f`; kept while its owner is as read; another value in 0 files |
| constant 0x715b/0x7b14 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x715b/0x7b15 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x715b/0x7b16 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x7148/0x715c | 103 | 109 | 1 | 2026/annotation-order.skp, 2026/feature-pack.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x7d64/0x7d65 | 401 | 401 | 1 | 2026/animation.skp, 2026/annotation-order.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x020e/0x1b58/0x1b59 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x020e/0x1b58/0x1b5a | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x020e/0x1b58/0x1b5b | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x020e/0x1b58/0x1b5c | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x020e/0x1b58/0x1b5d | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x020e/0x1b58/0x1b5e | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x733c/0x7364 | 426 | 475 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01000000`; kept while its owner is as read; another value in 0 files |
| constant 0x733c/0x7379 | 426 | 475 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x733c/0x737a | 426 | 475 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `8844e74a1857d63f`; kept while its owner is as read; another value in 0 files |
| constant 0x733c/0x737b | 426 | 475 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x733c/0x7388 | 22 | 24 | 1 | 2027/g-page-elemvis.skp, 2027/g-page-env.skp | `0a7d3a0000000c7d04000000000000ff0d7d00000000127d000000000e7d040000000000803f0f7d040000000000803f147d0400000000000000137d00000000`; kept while its owner is as read; another value in 0 files |
| constant 0x251c/0x251e/0x2328/0x232c | 49 | 49 | 1 | 2026/house-plus.skp, 2026/house.skp | `46000000`; kept while its owner is as read; another value in 0 files |
| constant 0x2710/0x36b0 | 397 | 6043 | 1 | 2026/animation.skp, 2026/annotation-order.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant 0x0064/0x0069 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant 0x0064/0x0071 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x0064/0x0072 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x0064/0x0073 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0100`; kept while its owner is as read; another value in 0 files |
| constant 0x0064/0x0079 | 423 | 423 | 1 | 2021/Clip2040_v1.skp, 2021/SpacerConnector.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant 0x0067/0x2328/0x232c | 0 | 0 | 0 | - | `5a000000`; kept while its owner is as read; another value in 0 files; no committed file; synthetic test only |
| constant 0x0068/0x2328/0x232c | 0 | 0 | 0 | - | `5a000000`; kept while its owner is as read; another value in 0 files; no committed file; synthetic test only |
| flag bits on edge | 425 | 389771 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on instance | 104 | 1985 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on image | 5 | 5 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2026/annotation-order.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on guide | 14 | 28 | 1 | 2022/Camera_holder_Magician.skp, 2024/OVHD_PANEL_SUPPORT.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on guide point | 14 | 15 | 1 | 2021/Clip2040_v1.skp, 2024/OVHD_PANEL_SUPPORT.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on polyline | 2 | 2 | 1 | 2026/annotation-order.skp, 2026/polyline3d.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on section plane | 25 | 27 | 1 | 2025/genuine_annotations_2025.skp, 2026/annotation-order.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on text | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on dimension | 32 | 42 | 1 | 2021/Clip2040_v1.skp, 2023/Mesa.skp | bits clear; kept while its owner is as read; another value in 0 files |
| flag bits on radial dimension | 11 | 11 | 1 | 2026/annotation-order.skp, 2026/dimension-radial-2.skp | bits clear; kept while its owner is as read; another value in 0 files |
| constant screenimage@info_found | 287 | 660 | 1 | 2021/tool_holder_4.skp, 2022/minecraft_torch.skp | `0`; kept while its owner is as read; another value in 0 files |
| constant hatch_pattern_settings@hasTexture | 122 | 122 | 1 | 2027/attr-nested.skp, 2027/f-hatch-pattern.skp | `0`; kept while its owner is as read; another value in 0 files |
| constant style item 7019 | 122 | 122 | 1 | 2027/attr-nested.skp, 2027/f-hatch-pattern.skp | the default hatch item; kept while its owner is as read; another value in 0 files |
| constant nprEdge image@id | 5 | 145 | 15 | 2026/style-sketchy.skp, pairs/webapp/box-sty-airbrush.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant image@id | 59 | 90 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2026/annotation-order.skp | `1`; another value is reported as lost; another value in 0 files |
| constant material@type | 407 | 642 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0`; kept while its owner is as read; another value in 0 files |
| constant layer material@type | 426 | 620 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0`; kept while its owner is as read; another value in 0 files |
| constant layer material@hasTexture | 426 | 620 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0`; kept while its owner is as read; another value in 0 files |
| constant layer material@colorizeType | 426 | 620 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0`; kept while its owner is as read; another value in 0 files |
| constant layer material@workflow | 413 | 607 | 1 | 2023/faceup_testing_model_1.skp, 2023/openskptestcube_1_2023.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant layer material pbrMR | 407 | 601 | 2 | 2025/SU_File.skp, 2025/attribute_bool_time_2025.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| layer material dictionaries | 0 | 0 | 0 | - | no block; kept while its owner is as read; another value in 0 files; no committed file; synthetic test only |
| constant Material17.solid_b | 355 | 635 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Material17.empty | 359 | 724 | 1 | 2013/annotation-order.skp, 2013/box.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant Texture17.b | 22 | 59 | 1 | 2017/annotation-order.skp, 2017/attributes.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Texture17.attrs | 29 | 80 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant Texture17.c | 32 | 89 | 2 | 2013/annotation-order.skp, 2014/annotation-order.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant Layer17.zero | 365 | 3974 | 1 | 2013/annotation-order.skp, 2013/box.skp | `0000` or a reference to its owner's own attribute container, written as 0; another value is reported as lost; another value in 0 files |
| constant Layer17.two | 376 | 4148 | 1 | 2013/annotation-order.skp, 2013/box.skp | `0001`; kept while its owner is as read; another value in 0 files |
| constant Layer17.empty | 376 | 4148 | 1 | 2013/annotation-order.skp, 2013/box.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant Layer17.kind | 376 | 4148 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant Layer17.colorize | 376 | 4148 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant Layer17.internal | 376 | 4148 | 112 | 2013/annotation-order.skp, 2013/box.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant LineStyle17.zero | 19 | 228 | 2 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | `0000` or a reference to its owner's own attribute container, written as 0; another value is reported as lost; another value in 0 files |
| constant LineStyle17.scales | 45 | 540 | 1 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | `000000000000f03f000000000000f03f000000000000f03f`; kept while its owner is as read; another value in 0 files |
| constant LineStyle17.name | 45 | 540 | 12 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | by position; kept while its owner is as read; another value in 0 files |
| constant LineStyle17.pattern | 45 | 540 | 12 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | by position; kept while its owner is as read; another value in 0 files |
| constant LineStyle17.pid2 | 19 | 228 | 86 | 2019/annotation-defaults.skp, 2019/annotation-order.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant Curve17.b | 354 | 48371 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant ArcCurve17.head[0] | 25 | 1769 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant ArcCurve17.head[1..5] | 25 | 1769 | 19 | 2013/annotation-order.skp, 2014/annotation-order.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant Anchor17.four | 24 | 84 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `04000000`; kept while its owner is as read; another value in 0 files |
| constant Text17.one | 21 | 40 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `01000000`; kept while its owner is as read; another value in 0 files |
| constant Text17.a | 21 | 40 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant Text17.b | 21 | 40 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Text17.tail | 21 | 40 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant Text17.tail[1] | 21 | 40 | 2 | 2013/annotation-order.skp, 2014/annotation-order.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant Ftc17.zero | 349 | 8431 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant Loop17.c[0] | 375 | 71988 | 2 | 2013/annotation-order.skp, 2013/box.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant Scene17.one | 6 | 9 | 1 | 3/annotation-order.skp, 3/match-photo.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant Scene17.thumb_kind | 16 | 28 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant Scene17.thumb_flags[1] | 24 | 25 | 1 | 2013/match-photo.skp, 2014/match-photo.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant Style17.three | 345 | 693 | 1 | 2013/annotation-order.skp, 2013/box.skp | `03000000`; kept while its owner is as read; another value in 0 files |
| constant Style17.empty | 345 | 693 | 1 | 2013/annotation-order.skp, 2013/box.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant Watermark17.zero | 21 | 24 | 1 | 2017/watermark-times.skp, pairs/make2017/style-wm-background.skp | `00`; kept while its owner is as read; another value in 0 files |
| watermark background byte | 21 | 24 | 2 | 2017/watermark-times.skp, pairs/make2017/style-wm-background.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant BackgroundImage17.zero | 10 | 10 | 1 | 2013/match-photo.skp, 2014/match-photo.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant BackgroundImage17.zero2 | 10 | 10 | 1 | 2013/match-photo.skp, 2014/match-photo.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant BackgroundImage17.one | 11 | 11 | 1 | 2013/match-photo.skp, 2014/match-photo.skp | `01`; kept while its owner is as read; another value in 0 files |
| constant BackgroundImage17.tail | 10 | 10 | 2 | 2013/match-photo.skp, 2014/match-photo.skp | `000000000000000000000000000000000000000000000000000000000000000000000000`, shorter in some releases; kept while its owner is as read; another value in 0 files |
| constant Shadow17.tail[13] | 29 | 47 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Camera17.one | 365 | 3873 | 1 | 2013/annotation-order.skp, 2013/box.skp | `0100`; kept while its owner is as read; another value in 0 files |
| constant Camera17.body[105..129] | 376 | 4047 | 1 | 2013/annotation-order.skp, 2013/box.skp | `000000000000000000000000000000000000000000000000`; kept while its owner is as read; another value in 0 files |
| constant Drawbase.locked | 355 | 454118 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Drawbase.soft | 375 | 75183 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Drawbase.smooth | 375 | 75183 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Space.groups | 26 | 201 | 1 | 2020/annotation-defaults.skp, 2020/annotation-order.skp | `00000000000000`; another value is reported as lost; another value in 0 files |
| constant Space.groups.3[4..6] | 26 | 201 | 1 | 2020/annotation-defaults.skp, 2020/annotation-order.skp | `0000`; kept while its owner is as read; another value in 0 files |
| constant Space.drawbase | 376 | 3988 | 2 | 2013/annotation-order.skp, 2013/box.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant AttrNamed.four | 365 | 5891 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; another value is reported as lost; another value in 0 files |
| constant Dib.quality | 2 | 2 | 1 | 2017/house-plus.skp, 2017/house.skp | `46000000`; kept while its owner is as read; another value in 0 files |
| constant Dib.subtype | 376 | 1454 | 2 | 2013/annotation-order.skp, 2013/box.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant material Dib.quality | 27 | 74 | 7 | 2013/annotation-order.skp, 2014/annotation-order.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant Axes17.shown | 376 | 376 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant Axes17.drawbase | 376 | 439 | 2 | 2013/annotation-order.skp, 2013/box.skp | `000101000000`, shorter in some releases; kept while its owner is as read; another value in 0 files |
| constant scene Axes17.shown | 45 | 63 | 1 | 2013/annotation-order.skp, 2013/match-photo.skp | derived by the writer; another value is reported as lost; another value in 0 files |
| constant File17.doc_type | 376 | 376 | 1 | 2013/annotation-order.skp, 2013/box.skp | `536b657463685570204d6f64656c`; kept while its owner is as read; another value in 0 files |
| constant File17.b15 | 376 | 376 | 4 | 2013/annotation-order.skp, 2013/box.skp | `010000000000000000000000000000`, shorter in some releases; kept while its owner is as read; another value in 0 files |
| constant File17.options_name | 376 | 376 | 1 | 2013/annotation-order.skp, 2013/box.skp | `empty`; kept while its owner is as read; another value in 0 files |
| constant File17.root[0] | 376 | 376 | 1 | 2013/annotation-order.skp, 2013/box.skp | `02000000`; kept while its owner is as read; another value in 0 files |
| constant File17.root[1] | 376 | 376 | 1 | 2013/annotation-order.skp, 2013/box.skp | `b0040000`; kept while its owner is as read; another value in 0 files |
| constant File17.root[4] | 268 | 268 | 1 | 2017/animation.skp, 2017/annotation-order.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant File17.z70 | 376 | 376 | 3 | 2013/annotation-order.skp, 2013/box.skp | `00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000`, shorter in some releases; kept while its owner is as read; another value in 0 files |
| constant File17.fonts_pre | 365 | 365 | 2 | 2013/annotation-order.skp, 2013/box.skp | `000000`, shorter in some releases; another value is reported as lost; another value in 0 files |
| constant File17.zero | 345 | 345 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant File17.dimension_defaults | 376 | 376 | 3 | 2013/annotation-order.skp, 2013/box.skp | `01050000000a000000010000000a000000ff0000ff333333333333e33f0000000000002440000000ff000000`, shorter in some releases; kept while its owner is as read; another value in 0 files |
| constant File17.text_defaults | 376 | 376 | 1 | 2013/annotation-order.skp, 2013/box.skp | `010000000001`; kept while its owner is as read; another value in 0 files |
| constant File17.view_photo | 345 | 345 | 4 | 2013/annotation-order.skp, 2013/box.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant File17.tail_count | 60 | 60 | 2 | 2018/annotation-order.skp, 2018/box.skp | derived by the writer; kept while its owner is as read; another value in 0 files |
| constant stream rendering +55 | 355 | 402 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; kept while its owner is as read; another value in 0 files |
| constant stream rendering +57 | 376 | 427 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; kept while its owner is as read; another value in 0 files |
| constant stream rendering +109 | 345 | 390 | 1 | 2013/annotation-order.skp, 2013/box.skp | `01000000`, pairs with 0x7364; kept while its owner is as read; another value in 0 files |
| constant stream rendering +164 | 376 | 427 | 1 | 2013/annotation-order.skp, 2013/box.skp | `01`, pairs with 0x7379; kept while its owner is as read; another value in 0 files |
| constant stream rendering +165 | 376 | 427 | 1 | 2013/annotation-order.skp, 2013/box.skp | `8844e74a1857d63f`, pairs with 0x737a; kept while its owner is as read; another value in 0 files |
| constant stream rendering +173 | 376 | 427 | 1 | 2013/annotation-order.skp, 2013/box.skp | `01`, pairs with 0x737b; kept while its owner is as read; another value in 0 files |
| constant stream rendering +206 | 376 | 376 | 2 | 2013/annotation-order.skp, 2013/box.skp | `0000000001000000` after the view's block, shorter in some releases; kept while its owner is as read; another value in 0 files |
| fixed-length record lengths | - | - | - | - | records of fixed length are read with no check of their length; the catalogue holds pairs, not lengths |

## Reported by SketchUp, not read

Keys that SketchUp's content dumps report and no public getter gives, from `crates/skpwright/tests/read_truth_gaps.txt`.

- `definition.point`: insertion point of a component, as SketchUp reports it
- `dimension.text_position`: a second position of a dimension's text, as SketchUp reports it
- `behavior.attributes`: dictionaries of a definition's behavior
- `model_behavior.attributes`: dictionaries of the model's behavior
- `loop.attributes`: dictionaries of a face loop
- `texture.attributes`: dictionaries of a texture
- `camera.focal_length`: focal length, derived from the field of view
- `camera.fov_is_height`: whether the field of view is vertical
- `camera.is_2d`: whether the camera is two-dimensional
- `scene_camera.focal_length`: focal length of a scene's camera
- `scene_camera.fov_is_height`: whether a scene's field of view is vertical
- `scene_camera.is_2d`: whether a scene's camera is two-dimensional
- `curve.is_polygon`: whether an arc is drawn as a polygon
- `radial_arc.is_polygon`: whether a radial dimension's arc is drawn as a polygon
- `radial_dimension.leader_break_point`: where a radial dimension's leader breaks
- `radial_dimension.plane`: the plane of a radial dimension
- `definition.casts_shadows`: whether a definition casts shadows
- `definition.hidden`: whether a definition is hidden
- `definition.internal`: the definition's internal flag
- `definition.layer`: the definition's layer
- `definition.material`: the definition's material
- `definition.receives_shadows`: whether a definition receives shadows
- `instance.glued_to`: the face an instance is glued to
- `face.area`: the area of a face
- `face.glued_instances`: the instances a face is glued to
- `face.plane`: the plane of a face
- `face.texture_projection_back`: back texture projection of a face
- `face.texture_projection_front`: front texture projection of a face
- `image.file_name`: the file name of an image
- `image.normal`: the normal of an image's plane
- `image.origin`: the origin of an image
- `image.pixel_size`: the pixel size of an image
- `image.rotation`: the rotation of an image
- `texture.pixel_size`: the pixel size of a texture
- `geo_location.LocationSource`: the source of a geo location
- `model.active_path`: the open editing context
- `model.active_style_changed`: whether the active style was modified
- `model.classifications`: the schema names the model loads
- `model.datum`: the geodetic datum
- `model.description`: the model's description
- `model.georeferenced`: whether the model is georeferenced
- `model.name`: the model's name
- `model.product_family`: the product family number
- `model.styles_active_style`: the name of the active style
- `model.tags`: the model's tags
- `model.title`: the model's title
- `named_options.Print.ComputeSizeFromScale`: whether the print size follows the scale
- `named_options.Print.FitToPage`: whether the view is fitted to the page
- `named_options.Print.Height`: the print height
- `named_options.Print.LineWeight`: the print line weight
- `named_options.Print.NumberOfPages`: the number of pages printed
- `named_options.Print.SizeInModel`: the print scale's length in the model
- `named_options.Print.SizeInPrint`: the print scale's length on paper
- `named_options.Print.Width`: the print width
- `model_behavior.always_faces_camera`: the model behavior's always-faces-camera flag
- `model_behavior.cuts_opening`: the model behavior's cuts-opening flag
- `model_behavior.glues_to_surface`: the model behavior's glues-to-surface flag
- `model_behavior.no_scale_mask`: the model behavior's no-scale mask
- `model_behavior.shadows_face_sun`: the model behavior's shadows-face-sun flag
- `model_behavior.snap`: the model behavior's snap value
- `material.colorize_deltas`: the colorize deltas of a material
- `material.display_name`: the name a material is shown with
- `material.material_type`: the type of a material
- `material.use_alpha`: whether a material uses its alpha
- `rendering.BandColor`: the band color of the rendering options
- `rendering.FaceColorMode`: the face color mode of the rendering options
- `rendering.SectionCutDrawEdges`: whether section cuts draw their edges
- `rendering.ShowViewName`: whether the view name is shown
- `scene_rendering.BandColor`: the band color of a scene's rendering options
- `scene_rendering.FaceColorMode`: the face color mode of a scene's rendering options
- `scene_rendering.SectionCutDrawEdges`: whether a scene's section cuts draw their edges
- `scene_rendering.ShowViewName`: whether a scene's view name is shown
- `scene.label`: the label of a scene
- `shadows.DayOfYear`: the day of the year of the sun position
- `shadows.SunDirection`: the sun direction
- `shadows.SunRise`: the sunrise time
- `shadows.SunRise_time_t`: the sunrise time as a time_t
- `shadows.SunSet`: the sunset time
- `shadows.SunSet_time_t`: the sunset time as a time_t
- `scene_shadows.DayOfYear`: the day of the year of a scene's sun position
- `scene_shadows.SunDirection`: a scene's sun direction
- `scene_shadows.SunRise`: a scene's sunrise time
- `scene_shadows.SunRise_time_t`: a scene's sunrise time as a time_t
- `scene_shadows.SunSet`: a scene's sunset time
- `scene_shadows.SunSet_time_t`: a scene's sunset time as a time_t
- `text.has_leader`: whether a text has a leader
- `text.line_weight`: the leader line weight of a text
