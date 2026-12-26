# Undecoded ledger

| Row | Files | Occurrences | Distinct values | Examples | Remark |
|---|---|---|---|---|---|
| opaque DefinitionLayer | 30 | 2589 | 3 | 2013/annotation-order.skp, 2014/annotation-order.skp | a definition's own layer record: known content, unused by SketchUp, dropped by its own conversion |
| opaque DefinitionMiddle | 3 | 3 | 2 | 2017/house-plus.skp, 2017/house.skp | the bytes of `Def17.mid` not as written (§7.1) |
| opaque GuideTail | 1 | 1 | 1 | 2018/annotation-order.skp | the bytes after a guide line's bounds (§10.3) |
| opaque LoopConvex | 17 | 406 | 1 | 2013/annotation-order.skp, 2014/annotation-order.skp | a loop's convexity byte, where not as written (§6.3) |
| opaque StyleItems | 2 | 2 | 2 | 2017/style-sketchy.skp, pairs/probe/style-f32-8.skp | a saved style's items, where not as written (§10.8) |
| carried CameraByte | 1 | 31 | 1 | third-party/theater-2026.skp | `0x34ce` of a camera (§16.9) |
| carried MetaString | 1 | 2 | 2 | 2024/startup_seed.skp | meta `0x6a`, `0x6b`, `0x6c`, `0x6e` (§16.1) |
| carried DisplayRecord | 1 | 2 | 2 | 2024/startup_seed.skp | display records `0x7384`, `0x7387` with a byte other than 0 (candidate) |
| carried FileLevelRecord | 0 | 0 | 0 | - | a file-level record the catalogue does not hold |
| carried ArchiveEntry | 0 | 0 | 0 | - | an archive entry the catalogue does not hold |
| scene thumbnail flag | 28 | 28 | 1 | 2013/match-photo.skp, 2014/match-photo.skp | the flag other than 1 of a scene without a thumbnail (§10.10, §16.15, candidate) |
| record 0x5fc5 | 1 | 1 | 1 | 2022/v_slot_RPI_mount.skp | a dimension-defaults word other than the written one (§16.13) |
| record 0x55fe | 10 | 13 | 1 | 2024/formulas.skp, 2027/h-text-attached.skp | a text's `0x55fe` other than `0x55fc` implies (§16.13) |
| record 0x55ff | 1 | 4 | 1 | 2024/formulas.skp | a text without the empty record `0x55ff` (§16.13) |
| face bit 0x40 | 18 | 36 | 1 | 2027/g-def-thumbcam.skp, 2027/g-group-hatch.skp | bit `0x40` of a face's `0x07d3` in the 2021+ container |
| unread value | 0 | 0 | 0 | - | an attribute value of a type not taken, read as nil and dropped |
| field Definition::flag | 90 | 1198 | 1 | 2013/annotation-order.skp, 2013/instance-scaled.skp | a definition with its flag clear |
| field GuidePoint::flag | 9 | 10 | 1 | 2021/Clip2040_v1.skp, 2025/genuine_annotations_2025.skp | a guide point's byte other than 1 |
| field Dimension::undecoded | 1 | 1 | 1 | 2021/Clip2040_v1.skp | a linear dimension's f64 other than 0 |
| field PageEnvironment::flags | 2 | 2 | 1 | 2027/g-page-env.skp, 2027/k-page-env-only.skp | a scene's `flag_a` or `flag_b` set |
| field Camera::undecoded | 3 | 6 | 1 | 2024/formulas.skp, 2025/genuine_scenes_2025.skp | two f64 other than 1 and 1000, or than 0 and 0 in a thumbnail camera (§16.9) |
| field Behavior::extra | 17 | 17 | 2 | 2013/annotation-order.skp, 2014/annotation-order.skp | a definition's word after its behavior, other than 0 (§16.5) |
| field Definition::point_m | 4 | 49 | 10 | 2017/house-plus.skp, 2017/house.skp | a definition's point other than zero (§7.1) |
| field Dictionary::flag | 757 | 1590 | 1 | 2013/annotation-order.skp, 2013/box.skp | a dictionary's flag other than 0 |
| constant 0x01f4/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x01f4/0x020a | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `6d6574612f6d6574612e646174` written as a constant; another value is lost with no note |
| constant 0x01f4/0x020f | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x01f4/0x0214 | 401 | 401 | 1 | 2026/animation.skp, 2026/annotation-order.skp | `00` written as a constant; another value is lost with no note |
| constant 0x01f9/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x1770/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x1771/0x0063 | 420 | 420 | 1 | 2022/Camera_holder_Magician.skp, 2022/Outlet_Lock.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x1388/0x139e | 422 | 2309 | 1 | 2021/Clip2040_v1.skp, 2021/tool_holder_4.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x07d0/0x07d3 | 426 | 908 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `06` written as a constant; another value is lost with no note |
| constant 0x1388/0x139f | 6 | 6 | 1 | 2027/proc-copyalong-corners.skp, 2027/proc-copyalong-entire.skp | `01` written as a constant; another value is lost with no note |
| constant 0x34bc/0x34c6 | 426 | 2361 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01` written as a constant; another value is lost with no note |
| constant 0x34bc/0x34c7 | 426 | 2361 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x34bc/0x34c8 | 426 | 2361 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x55f0/0x55f6 | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | `01` written as a constant; another value is lost with no note |
| constant 0x55f0/0x55f8 | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | `00` written as a constant; another value is lost with no note |
| constant 0x55f0/0x55fb | 47 | 82 | 1 | 2024/formulas.skp, 2025/genuine_annotations_2025.skp | `01000000` written as a constant; another value is lost with no note |
| constant 0x4a38/0x4a3a | 407 | 41651 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x4076/0x4079 | 426 | 5112 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `000000000000f03f` written as a constant; another value is lost with no note |
| constant 0x4076/0x407a | 426 | 5112 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `000000000000f03f` written as a constant; another value is lost with no note |
| constant 0x4076/0x407c | 426 | 5112 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x32c8/0x32ca | 426 | 620 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01` written as a constant; another value is lost with no note |
| constant 0x32c8/0x32cb | 426 | 1352 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x3e80/0x3e81 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x3e80/0x3e82 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x3e80/0x3e84 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x3e80/0x3e85 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x57e4/0x57e8 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01000000` written as a constant; another value is lost with no note |
| constant 0x57e4/0x57e9 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x57e4/0x57eb | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fb7 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fb8 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `05000000` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fb9 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0a000000` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fba | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01000000` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fbc | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0a000000` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fbe | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `ff0000ff` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fc1 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `333333333333e33f` written as a constant; another value is lost with no note |
| constant 0x5fb4/0x5fc3 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0000000000002440` written as a constant; another value is lost with no note |
| constant 0x2ee0/0x2ee2 | 287 | 303 | 1 | 2021/tool_holder_4.skp, 2022/minecraft_torch.skp | `00` written as a constant; another value is lost with no note |
| constant 0x2af8/0x2afa | 0 | 0 | 0 | - | `00000000` written as a constant; another value is lost with no note |
| constant 0x2af8/0x2afe | 0 | 0 | 0 | - | `00000000` written as a constant; another value is lost with no note |
| constant 0x2904/0x2906 | 0 | 0 | 0 | - | `01` written as a constant; another value is lost with no note |
| constant 0x2904/0x2909 | 0 | 0 | 0 | - | `000000000000000000000000000000000000000000000000` written as a constant; another value is lost with no note |
| constant 0x2904/0x290a | 0 | 0 | 0 | - | `0000000000000000` written as a constant; another value is lost with no note |
| constant 0x2904/0x290b | 0 | 0 | 0 | - | `00000000` written as a constant; another value is lost with no note |
| constant 0x715b/0x7b11 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x715b/0x7b12 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `0000803f` written as a constant; another value is lost with no note |
| constant 0x715b/0x7b13 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `0000803f` written as a constant; another value is lost with no note |
| constant 0x715b/0x7b14 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00` written as a constant; another value is lost with no note |
| constant 0x715b/0x7b15 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x715b/0x7b16 | 103 | 111 | 1 | 2025/genuine_scenes_2025.skp, 2026/annotation-order.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x7148/0x715c | 103 | 109 | 1 | 2026/annotation-order.skp, 2026/feature-pack.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x7d64/0x7d65 | 401 | 401 | 1 | 2026/animation.skp, 2026/annotation-order.skp | `empty` written as a constant; another value is lost with no note |
| constant 0x1b58/0x1b59 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x1b58/0x1b5a | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00000000` written as a constant; another value is lost with no note |
| constant 0x1b58/0x1b5b | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x1b58/0x1b5c | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x1b58/0x1b5d | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x1b58/0x1b5e | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x0064/0x0069 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `01` written as a constant; another value is lost with no note |
| constant 0x0064/0x0071 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x0064/0x0072 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `00` written as a constant; another value is lost with no note |
| constant 0x0064/0x0073 | 426 | 426 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | `0100` written as a constant; another value is lost with no note |
| constant 0x0064/0x0079 | 423 | 423 | 1 | 2021/Clip2040_v1.skp, 2021/SpacerConnector.skp | `00` written as a constant; another value is lost with no note |
| constant 0x2328/0x232c | 0 | 0 | 0 | - | `5a000000` written as a constant; another value is lost with no note |
| constant 0x733c rendering record | 426 | 475 | 1 | 2021/Bloc_parebaignoire_TO_STL.skp, 2021/Clip2040_v1.skp | 0x7364 `01000000`, 0x7379 `01`, 0x737a `8844e74a1857d63f`, 0x737b `01`; another value is reported |
| constant stream rendering +55 | 352 | 397 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00`; another value is reported |
| constant stream rendering +57 | 373 | 422 | 1 | 2013/annotation-order.skp, 2013/box.skp | `00000000`; another value is reported |
| constant stream rendering +109 | 342 | 385 | 1 | 2013/annotation-order.skp, 2013/box.skp | `01000000`, pairs with 0x7364; another value is reported |
| constant stream rendering +164 | 373 | 422 | 1 | 2013/annotation-order.skp, 2013/box.skp | `01`, pairs with 0x7379; another value is reported |
| constant stream rendering +165 | 373 | 422 | 1 | 2013/annotation-order.skp, 2013/box.skp | `8844e74a1857d63f`, pairs with 0x737a; another value is reported |
| constant stream rendering +173 | 373 | 422 | 1 | 2013/annotation-order.skp, 2013/box.skp | `01`, pairs with 0x737b; another value is reported |
| constant stream rendering +206 | 373 | 373 | 2 | 2013/annotation-order.skp, 2013/box.skp | `0000000001000000` after the view's block, its first four bytes before release 6; another value is reported |
| fixed-length record lengths | - | - | - | - | records of fixed length are read with no check of their length; the catalogue holds pairs, not lengths |
