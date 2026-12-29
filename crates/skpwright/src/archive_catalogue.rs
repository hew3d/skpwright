//! The catalogue of the 2021+ container (design D8): every (parent tag,
//! tag) pair of `model.dat` and of `meta/meta.dat`, and every entry-name
//! pattern, that a committed file holds or a writer writes. The tables are
//! printed from the corpus and from the writers' files of it by the census
//! example's `catalogue` command and pasted here; a test checks that every
//! committed file lies within them.
//!
//! One pair is not among those the command prints and has to be kept when
//! its output is pasted: (0x7158, 0x2135) of `MODEL_PAIRS`, the inline
//! scene preview. `tests/scene_thumbnail_inline.rs` fails without it.
//!
//! Before the readers run, [`scan`] looks for what lies outside: a record
//! whose (parent, tag) the catalogue does not hold, and an entry whose name
//! matches no pattern. A record at file level (a child of the top record
//! `0x01f4` or of a [`SETTINGS_SECTIONS`] section directly under it), a
//! child of the top record `0x0064` of `meta.dat` and an entry are carried and written back (`carried::Unrecognized`); any other
//! record is one `Diagnostic::Skipped`. The scan descends only into the
//! containers of a pair it knows (§16.2: a leaf payload may tile as
//! records).

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

use std::collections::BTreeSet;

use crate::archive_tree::is_container;
use crate::budget::Budget;
use crate::extract::le_bytes;
use crate::Diagnostic;

/// The containers of `meta/meta.dat` (§16.1): the top record, the save
/// history and its list and entries.
pub(crate) const META_CONTAINERS: &[u16] = &[0x64, 0x78, 0xC8, 0xC9, 0xCA];

/// The settings sections: each a direct child of `0x01f4` that the writer
/// builds from document settings and whose known children hold no
/// persistent id, no reference and no count of anything else. An unknown
/// child of one is carried as a file-level record. Of the sections that
/// otherwise qualify, the text defaults `0x01fe` and the dimension defaults
/// `0x01ff` name a font by its id, and the classifications `0x0205` name an
/// archive entry: none of the three is listed.
pub(crate) const SETTINGS_SECTIONS: &[u16] = &[
    0x01FA, // the camera `0x34bc` (§16.9)
    0x01FB, // the rendering options `0x733c` (§16.10)
    0x01FC, // the model axes `0x4650`
    0x0200, // the option sets `0x61a8` (§16.12)
    0x0204, // the shadow info `0x6590` (§16.11)
    0x020E, // the model's behavior `0x1b58` (§16.5)
];

/// The parents whose unknown children the readers report themselves: the
/// entity container, the wrapper of a procedure's result and its list, and
/// the snap list and a snap (`archive_read::report_unknown`), and a typed
/// value and an array of them, whose value types the reader reports as
/// `Diagnostic::UnreadValue` (§16.8).
const READER_CHECKED: &[u16] = &[0x1388, 0x13A4, 0x13EC, 0x139D, 0x38A4, 0x38AE, 0x7530];

/// Every (parent, tag) pair of `model.dat`; the top record's parent is 0.
/// Sorted. (0x7158, 0x2135), the inline scene preview (§16.15), was added
/// by hand: no committed file holds it and no writer writes it.
#[rustfmt::skip]
pub(crate) const MODEL_PAIRS: &[(u16, u16)] = &[
    (0x0000, 0x01F4),
    (0x01F4, 0x0063),
    (0x01F4, 0x01F5),
    (0x01F4, 0x01F6),
    (0x01F4, 0x01F7),
    (0x01F4, 0x01F8),
    (0x01F4, 0x01F9),
    (0x01F4, 0x01FA),
    (0x01F4, 0x01FB),
    (0x01F4, 0x01FC),
    (0x01F4, 0x01FD),
    (0x01F4, 0x01FE),
    (0x01F4, 0x01FF),
    (0x01F4, 0x0200),
    (0x01F4, 0x0201),
    (0x01F4, 0x0202),
    (0x01F4, 0x0203),
    (0x01F4, 0x0204),
    (0x01F4, 0x0205),
    (0x01F4, 0x0206),
    (0x01F4, 0x0207),
    (0x01F4, 0x0208),
    (0x01F4, 0x0209),
    (0x01F4, 0x020A),
    (0x01F4, 0x020C),
    (0x01F4, 0x020D),
    (0x01F4, 0x020E),
    (0x01F4, 0x020F),
    (0x01F4, 0x0210),
    (0x01F4, 0x0211),
    (0x01F4, 0x0213),
    (0x01F4, 0x0214),
    (0x01F4, 0x0215),
    (0x01F4, 0x0218),
    (0x01F5, 0x03E8),
    (0x01F6, 0x1388),
    (0x01F7, 0x30D4),
    (0x01F8, 0x3A98),
    (0x01F9, 0x0063),
    (0x01F9, 0x1770),
    (0x01FA, 0x34BC),
    (0x01FB, 0x733C),
    (0x01FC, 0x4650),
    (0x01FD, 0x4E20),
    (0x01FE, 0x57E4),
    (0x01FF, 0x5FB4),
    (0x0200, 0x61A8),
    (0x0203, 0x2CEC),
    (0x0204, 0x6590),
    (0x0205, 0x6784),
    (0x0206, 0x6978),
    (0x0207, 0x6D60),
    (0x0208, 0x4074),
    (0x0209, 0x36B1),
    (0x020E, 0x1B58),
    (0x0210, 0x7918),
    (0x0213, 0x7D64),
    (0x0215, 0x7D82),
    (0x03E8, 0x03E9),
    (0x05DC, 0x05DD),
    (0x05DC, 0x05DE),
    (0x05DD, 0x36B1),
    (0x07D0, 0x05DC),
    (0x07D0, 0x07D1),
    (0x07D0, 0x07D2),
    (0x07D0, 0x07D3),
    (0x09C4, 0x05DC),
    (0x09C4, 0x09C5),
    (0x0BB8, 0x07D0),
    (0x0BB8, 0x0BB9),
    (0x0BB8, 0x0BBA),
    (0x0BB8, 0x0BBB),
    (0x0DAC, 0x07D0),
    (0x0DAC, 0x0DAD),
    (0x0DAC, 0x0DAE),
    (0x0DAC, 0x0DAF),
    (0x0DAE, 0x1194),
    (0x0FA0, 0x0FA1),
    (0x0FA0, 0x0FA2),
    (0x1194, 0x1195),
    (0x1195, 0x0FA0),
    (0x1388, 0x07D0),
    (0x1388, 0x1389),
    (0x1388, 0x138A),
    (0x1388, 0x138B),
    (0x1388, 0x138C),
    (0x1388, 0x138D),
    (0x1388, 0x138E),
    (0x1388, 0x1390),
    (0x1388, 0x1391),
    (0x1388, 0x1392),
    (0x1388, 0x1393),
    (0x1388, 0x1394),
    (0x1388, 0x1395),
    (0x1388, 0x1396),
    (0x1388, 0x1397),
    (0x1388, 0x1398),
    (0x1388, 0x1399),
    (0x1388, 0x139A),
    (0x1388, 0x139B),
    (0x1388, 0x139D),
    (0x1388, 0x139E),
    (0x1388, 0x139F),
    (0x1388, 0x13A0),
    (0x1388, 0x13A4),
    (0x1389, 0x09C4),
    (0x138A, 0x0BB8),
    (0x138B, 0x0DAC),
    (0x138C, 0x1964),
    (0x138D, 0x1D4C),
    (0x1390, 0x1F40),
    (0x1391, 0x4269),
    (0x1392, 0x426C),
    (0x1393, 0x445C),
    (0x1396, 0x4A38),
    (0x1397, 0x4C2C),
    (0x1398, 0x55F0),
    (0x1399, 0x5BCC),
    (0x139B, 0x639F),
    (0x139D, 0x7530),
    (0x13A4, 0x13EC),
    (0x13EC, 0x1388),
    (0x157C, 0x1388),
    (0x157C, 0x157D),
    (0x157C, 0x157E),
    (0x157C, 0x157F),
    (0x157C, 0x1580),
    (0x157C, 0x1581),
    (0x157C, 0x1582),
    (0x157C, 0x1583),
    (0x157C, 0x1585),
    (0x157C, 0x1588),
    (0x157C, 0x1B58),
    (0x1585, 0x251C),
    (0x1588, 0x7EC2),
    (0x1770, 0x0063),
    (0x1770, 0x05DC),
    (0x1770, 0x1771),
    (0x1771, 0x0063),
    (0x1771, 0x157C),
    (0x1964, 0x07D0),
    (0x1964, 0x1965),
    (0x1964, 0x1966),
    (0x1964, 0x1967),
    (0x1964, 0x1968),
    (0x1964, 0x1969),
    (0x1B58, 0x1B59),
    (0x1B58, 0x1B5A),
    (0x1B58, 0x1B5B),
    (0x1B58, 0x1B5C),
    (0x1B58, 0x1B5D),
    (0x1B58, 0x1B5E),
    (0x1D4C, 0x1964),
    (0x1F40, 0x1964),
    (0x2328, 0x2329),
    (0x2328, 0x232A),
    (0x2328, 0x232C),
    (0x251C, 0x251D),
    (0x251C, 0x251E),
    (0x251D, 0x34BC),
    (0x251E, 0x2328),
    (0x2710, 0x2711),
    (0x2710, 0x2712),
    (0x2710, 0x36B0),
    (0x2711, 0x2713),
    (0x2712, 0x2713),
    (0x2713, 0x2714),
    (0x2713, 0x2715),
    (0x2713, 0x2716),
    (0x2713, 0x2717),
    (0x2717, 0x2718),
    (0x2718, 0x2719),
    (0x2718, 0x271A),
    (0x2CEC, 0x2CED),
    (0x2CEC, 0x2CEE),
    (0x2CED, 0x2EE0),
    (0x2EE0, 0x05DC),
    (0x2EE0, 0x2EE1),
    (0x2EE0, 0x2EE2),
    (0x2EE0, 0x2EE3),
    (0x2EE0, 0x2EE4),
    (0x2EE0, 0x2EE5),
    (0x2EE0, 0x2EE6),
    (0x2EE0, 0x2EE7),
    (0x2EE0, 0x2EE8),
    (0x2EE0, 0x2EE9),
    (0x2EE0, 0x2EEA),
    (0x2EE0, 0x2EEB),
    (0x2EE0, 0x2EEC),
    (0x2EE0, 0x2EED),
    (0x2EE0, 0x2EEE),
    (0x2EE0, 0x2EEF),
    (0x2EE6, 0x2328),
    (0x2EE6, 0x232D),
    (0x30D4, 0x05DC),
    (0x30D4, 0x30D5),
    (0x30D4, 0x30D6),
    (0x30D5, 0x32C8),
    (0x32C8, 0x05DC),
    (0x32C8, 0x32CA),
    (0x32C8, 0x32CB),
    (0x32C8, 0x32CC),
    (0x32C8, 0x32CD),
    (0x32C8, 0x32CE),
    (0x32C8, 0x32CF),
    (0x34BC, 0x34BD),
    (0x34BC, 0x34BE),
    (0x34BC, 0x34BF),
    (0x34BC, 0x34C0),
    (0x34BC, 0x34C1),
    (0x34BC, 0x34C2),
    (0x34BC, 0x34C3),
    (0x34BC, 0x34C4),
    (0x34BC, 0x34C5),
    (0x34BC, 0x34C6),
    (0x34BC, 0x34C7),
    (0x34BC, 0x34C8),
    (0x34BC, 0x34C9),
    (0x34BC, 0x34CA),
    (0x34BC, 0x34CB),
    (0x34BC, 0x34CC),
    (0x34BC, 0x34CD),
    (0x34BC, 0x34CE),
    (0x36B1, 0x36B2),
    (0x36B2, 0x2710),
    (0x36B2, 0x36B3),
    (0x36B3, 0x36B0),
    (0x36B3, 0x36B4),
    (0x36B3, 0x36B5),
    (0x36B3, 0x36B7),
    (0x36B5, 0x36B6),
    (0x36B5, 0x38A4),
    (0x38A4, 0x38A7),
    (0x38A4, 0x38A9),
    (0x38A4, 0x38AA),
    (0x38A4, 0x38AC),
    (0x38A4, 0x38AD),
    (0x38A4, 0x38AE),
    (0x38A4, 0x38AF),
    (0x38A4, 0x38B4),
    (0x38A4, 0x38B5),
    (0x38AE, 0x38A4),
    (0x3A98, 0x05DC),
    (0x3A98, 0x3A99),
    (0x3A98, 0x3A9A),
    (0x3A98, 0x3A9B),
    (0x3A99, 0x3C8C),
    (0x3A9B, 0x3E80),
    (0x3C8C, 0x05DC),
    (0x3C8C, 0x3C8D),
    (0x3C8C, 0x3C8E),
    (0x3C8C, 0x3C8F),
    (0x3C8C, 0x3C90),
    (0x3C8C, 0x3C91),
    (0x3C8F, 0x32C8),
    (0x3E80, 0x3E81),
    (0x3E80, 0x3E82),
    (0x3E80, 0x3E83),
    (0x3E80, 0x3E84),
    (0x3E80, 0x3E85),
    (0x4074, 0x05DC),
    (0x4074, 0x4075),
    (0x4075, 0x4076),
    (0x4076, 0x05DC),
    (0x4076, 0x4077),
    (0x4076, 0x4078),
    (0x4076, 0x4079),
    (0x4076, 0x407A),
    (0x4076, 0x407B),
    (0x4076, 0x407C),
    (0x4268, 0x07D0),
    (0x4269, 0x4268),
    (0x4269, 0x426A),
    (0x4269, 0x426B),
    (0x426C, 0x4268),
    (0x426C, 0x426D),
    (0x426C, 0x426E),
    (0x426C, 0x426F),
    (0x445C, 0x07D0),
    (0x445C, 0x445D),
    (0x445C, 0x445E),
    (0x445C, 0x445F),
    (0x445C, 0x4460),
    (0x4650, 0x07D0),
    (0x4650, 0x4651),
    (0x4650, 0x4652),
    (0x4650, 0x4653),
    (0x4650, 0x4654),
    (0x4A38, 0x05DC),
    (0x4A38, 0x4A39),
    (0x4A38, 0x4A3A),
    (0x4A38, 0x4A3B),
    (0x4A38, 0x4A3C),
    (0x4C2C, 0x4A38),
    (0x4C2C, 0x4C2D),
    (0x4E20, 0x4E21),
    (0x4E21, 0x5014),
    (0x5014, 0x05DC),
    (0x5014, 0x5015),
    (0x5014, 0x5016),
    (0x5014, 0x5017),
    (0x5014, 0x5018),
    (0x5014, 0x5019),
    (0x5014, 0x501A),
    (0x5208, 0x5209),
    (0x5208, 0x520A),
    (0x5208, 0x520B),
    (0x5208, 0x520C),
    (0x520B, 0x53FC),
    (0x520C, 0x53FC),
    (0x53FC, 0x53FD),
    (0x53FC, 0x53FE),
    (0x55F0, 0x07D0),
    (0x55F0, 0x55F1),
    (0x55F0, 0x55F2),
    (0x55F0, 0x55F3),
    (0x55F0, 0x55F4),
    (0x55F0, 0x55F5),
    (0x55F0, 0x55F6),
    (0x55F0, 0x55F7),
    (0x55F0, 0x55F8),
    (0x55F0, 0x55F9),
    (0x55F0, 0x55FA),
    (0x55F0, 0x55FB),
    (0x55F0, 0x55FC),
    (0x55F0, 0x55FD),
    (0x55F0, 0x55FE),
    (0x55F0, 0x55FF),
    (0x55F4, 0x5208),
    (0x57E4, 0x57E5),
    (0x57E4, 0x57E6),
    (0x57E4, 0x57E7),
    (0x57E4, 0x57E8),
    (0x57E4, 0x57E9),
    (0x57E4, 0x57EA),
    (0x57E4, 0x57EB),
    (0x57E4, 0x57EC),
    (0x57E4, 0x57ED),
    (0x59D8, 0x07D0),
    (0x59D8, 0x59D9),
    (0x59D8, 0x59DA),
    (0x59D8, 0x59DB),
    (0x59D8, 0x59DC),
    (0x5BCC, 0x59D8),
    (0x5BCC, 0x5BCD),
    (0x5BCC, 0x5BCE),
    (0x5BCC, 0x5BCF),
    (0x5BCC, 0x5BD0),
    (0x5BCC, 0x5BD1),
    (0x5BCC, 0x5BD2),
    (0x5BCC, 0x5BD3),
    (0x5BCC, 0x5BD4),
    (0x5BCD, 0x5208),
    (0x5BCE, 0x5208),
    (0x5FB4, 0x5FB5),
    (0x5FB4, 0x5FB6),
    (0x5FB4, 0x5FB7),
    (0x5FB4, 0x5FB8),
    (0x5FB4, 0x5FB9),
    (0x5FB4, 0x5FBA),
    (0x5FB4, 0x5FBB),
    (0x5FB4, 0x5FBC),
    (0x5FB4, 0x5FBD),
    (0x5FB4, 0x5FBE),
    (0x5FB4, 0x5FBF),
    (0x5FB4, 0x5FC0),
    (0x5FB4, 0x5FC1),
    (0x5FB4, 0x5FC2),
    (0x5FB4, 0x5FC3),
    (0x5FB4, 0x5FC4),
    (0x5FB4, 0x5FC5),
    (0x5FB4, 0x5FC6),
    (0x61A8, 0x61A9),
    (0x61A9, 0x61AA),
    (0x61AA, 0x61AB),
    (0x61AA, 0x61AC),
    (0x61AC, 0x38A4),
    (0x61AC, 0x61AD),
    (0x639C, 0x639D),
    (0x639C, 0x639E),
    (0x639F, 0x63A0),
    (0x63A0, 0x639C),
    (0x6590, 0x05DC),
    (0x6590, 0x6591),
    (0x6590, 0x6592),
    (0x6590, 0x6593),
    (0x6590, 0x6594),
    (0x6590, 0x6595),
    (0x6590, 0x6596),
    (0x6590, 0x6597),
    (0x6590, 0x6598),
    (0x6590, 0x6599),
    (0x6590, 0x659A),
    (0x6590, 0x659B),
    (0x6590, 0x659C),
    (0x6590, 0x659D),
    (0x6590, 0x659E),
    (0x6590, 0x659F),
    (0x6590, 0x65A0),
    (0x6784, 0x6785),
    (0x6784, 0x6786),
    (0x6784, 0x6787),
    (0x6978, 0x05DC),
    (0x6978, 0x6979),
    (0x6978, 0x697A),
    (0x6978, 0x697B),
    (0x6978, 0x697C),
    (0x6979, 0x6B6C),
    (0x697B, 0x6B6C),
    (0x6B6C, 0x05DC),
    (0x6B6C, 0x6B6D),
    (0x6B6C, 0x6B6E),
    (0x6B6C, 0x6B6F),
    (0x6B6C, 0x6B70),
    (0x6D60, 0x05DC),
    (0x6D60, 0x6D61),
    (0x6D60, 0x6D62),
    (0x6D61, 0x7148),
    (0x6F54, 0x05DC),
    (0x6F54, 0x6F55),
    (0x6F54, 0x6F56),
    (0x7148, 0x6F54),
    (0x7148, 0x7149),
    (0x7148, 0x714A),
    (0x7148, 0x714B),
    (0x7148, 0x714C),
    (0x7148, 0x714D),
    (0x7148, 0x714E),
    (0x7148, 0x714F),
    (0x7148, 0x7150),
    (0x7148, 0x7151),
    (0x7148, 0x7152),
    (0x7148, 0x7153),
    (0x7148, 0x7154),
    (0x7148, 0x7155),
    (0x7148, 0x7156),
    (0x7148, 0x7157),
    (0x7148, 0x7158),
    (0x7148, 0x7159),
    (0x7148, 0x715A),
    (0x7148, 0x715B),
    (0x7148, 0x715C),
    (0x714A, 0x34BC),
    (0x714D, 0x733C),
    (0x714E, 0x6590),
    (0x714F, 0x4650),
    (0x7158, 0x2134),
    (0x7158, 0x2135),
    (0x715B, 0x7B0F),
    (0x715B, 0x7B10),
    (0x715B, 0x7B11),
    (0x715B, 0x7B12),
    (0x715B, 0x7B13),
    (0x715B, 0x7B14),
    (0x715B, 0x7B15),
    (0x715B, 0x7B16),
    (0x733C, 0x05DC),
    (0x733C, 0x733D),
    (0x733C, 0x733E),
    (0x733C, 0x733F),
    (0x733C, 0x7340),
    (0x733C, 0x7341),
    (0x733C, 0x7342),
    (0x733C, 0x7343),
    (0x733C, 0x7344),
    (0x733C, 0x7345),
    (0x733C, 0x7346),
    (0x733C, 0x7347),
    (0x733C, 0x7348),
    (0x733C, 0x7349),
    (0x733C, 0x734B),
    (0x733C, 0x734C),
    (0x733C, 0x734D),
    (0x733C, 0x734E),
    (0x733C, 0x734F),
    (0x733C, 0x7350),
    (0x733C, 0x7351),
    (0x733C, 0x7352),
    (0x733C, 0x7353),
    (0x733C, 0x7354),
    (0x733C, 0x7355),
    (0x733C, 0x7356),
    (0x733C, 0x7357),
    (0x733C, 0x7358),
    (0x733C, 0x7359),
    (0x733C, 0x735A),
    (0x733C, 0x735B),
    (0x733C, 0x735C),
    (0x733C, 0x735D),
    (0x733C, 0x735E),
    (0x733C, 0x735F),
    (0x733C, 0x7360),
    (0x733C, 0x7361),
    (0x733C, 0x7362),
    (0x733C, 0x7363),
    (0x733C, 0x7364),
    (0x733C, 0x7365),
    (0x733C, 0x7366),
    (0x733C, 0x7367),
    (0x733C, 0x7368),
    (0x733C, 0x7369),
    (0x733C, 0x736A),
    (0x733C, 0x736B),
    (0x733C, 0x736C),
    (0x733C, 0x736D),
    (0x733C, 0x736E),
    (0x733C, 0x736F),
    (0x733C, 0x7370),
    (0x733C, 0x7371),
    (0x733C, 0x7372),
    (0x733C, 0x7373),
    (0x733C, 0x7374),
    (0x733C, 0x7375),
    (0x733C, 0x7376),
    (0x733C, 0x7377),
    (0x733C, 0x7378),
    (0x733C, 0x7379),
    (0x733C, 0x737A),
    (0x733C, 0x737B),
    (0x733C, 0x737C),
    (0x733C, 0x737D),
    (0x733C, 0x737E),
    (0x733C, 0x737F),
    (0x733C, 0x7380),
    (0x733C, 0x7381),
    (0x733C, 0x7382),
    (0x733C, 0x7383),
    (0x733C, 0x7384),
    (0x733C, 0x7385),
    (0x733C, 0x7386),
    (0x733C, 0x7387),
    (0x733C, 0x7388),
    (0x733C, 0x7389),
    (0x733C, 0x738A),
    (0x733C, 0x738B),
    (0x733C, 0x738C),
    (0x7530, 0x07D0),
    (0x7530, 0x7531),
    (0x7530, 0x7532),
    (0x7530, 0x7533),
    (0x7530, 0x7534),
    (0x7530, 0x7535),
    (0x7918, 0x05DC),
    (0x7918, 0x7919),
    (0x7918, 0x791A),
    (0x7919, 0x7B0C),
    (0x7B0C, 0x05DC),
    (0x7B0C, 0x7B0D),
    (0x7B0C, 0x7B0E),
    (0x7B0E, 0x2134),
    (0x7D64, 0x7D65),
    (0x7D82, 0x7D83),
    (0x7D82, 0x7D84),
    (0x7EC2, 0x7EC3),
    (0x7EC2, 0x7EC4),
    (0x7EC2, 0x7EC5),
    (0x7EC2, 0x7EC6),
];

/// Every (parent, tag) pair of `meta/meta.dat`; the top record's parent is
/// 0. Sorted.
#[rustfmt::skip]
pub(crate) const META_PAIRS: &[(u16, u16)] = &[
    (0x0000, 0x0064),
    (0x0064, 0x0066),
    (0x0064, 0x0067),
    (0x0064, 0x0068),
    (0x0064, 0x0069),
    (0x0064, 0x006A),
    (0x0064, 0x006B),
    (0x0064, 0x006C),
    (0x0064, 0x006D),
    (0x0064, 0x006E),
    (0x0064, 0x006F),
    (0x0064, 0x0070),
    (0x0064, 0x0071),
    (0x0064, 0x0072),
    (0x0064, 0x0073),
    (0x0064, 0x0074),
    (0x0064, 0x0075),
    (0x0064, 0x0076),
    (0x0064, 0x0077),
    (0x0064, 0x0078),
    (0x0064, 0x0079),
    (0x0078, 0x00C8),
    (0x00C8, 0x00C9),
    (0x00C9, 0x00CA),
    (0x00CA, 0x00CB),
    (0x00CA, 0x00CC),
    (0x00CA, 0x00CD),
];

/// Every entry-name pattern ([`entry_pattern`]). Sorted.
#[rustfmt::skip]
pub(crate) const ENTRY_PATTERNS: &[&str] = &[
    "classifications/",
    "environments/",
    "hatchpatterns/",
    "matched_photos/",
    "materials/",
    "meta/",
    "model.dat",
    "scene_thumbnails/",
    "styles/",
    "thumbnails/",
    "watermarks/",
];

/// The pattern of an entry name: its first folder with the slash, or the
/// whole name for an entry outside any folder. The members of a folder are
/// named by what the files name them (a material's texture, a scene's
/// thumbnail), so the folder is the pattern.
pub(crate) fn entry_pattern(name: &str) -> &str {
    name.split_inclusive('/').next().unwrap_or(name)
}

/// Whether `name` matches a pattern of [`ENTRY_PATTERNS`].
pub(crate) fn is_known_entry(name: &str) -> bool {
    ENTRY_PATTERNS.binary_search(&entry_pattern(name)).is_ok()
}

/// The records that tile `data` exactly, with the offset of each payload
/// (`base` being that of `data`); `None` when they do not tile, or once
/// `budget` is spent.
fn split<'a>(data: &'a [u8], base: usize, budget: &Budget) -> Option<Vec<(u16, &'a [u8], usize)>> {
    let mut out = Vec::new();
    let mut o = 0usize;
    while o < data.len() {
        let [t0, t1, l0, l1, l2, l3] = le_bytes::<6>(data, o)?;
        let tag = u16::from_le_bytes([t0, t1]);
        let len = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
        let start = o.saturating_add(6);
        let body = data.get(start..)?.get(..len)?;
        budget.charge(1).ok()?;
        budget
            .reserve_of::<(Found<'_>, (u16, &[u8], usize))>(1)
            .ok()?;
        out.push((tag, body, base.saturating_add(start)));
        o = start.saturating_add(len);
    }
    Some(out)
}

/// One record found by a walk: its parent's tag, its tag, payload and the
/// payload's offset, and its depth (1 for the top record).
struct Found<'a> {
    parent: u16,
    tag: u16,
    data: &'a [u8],
    off: usize,
    depth: usize,
    /// The tag of its ancestor at depth 2, a direct child of the top.
    section: Option<u16>,
}

/// Walk the records of `data`, depth first in file order, calling `visit`
/// with each; a record is descended into when it is a container and
/// `visit` returns true. Ends early once `budget` is spent.
fn walk<'a>(
    data: &'a [u8],
    budget: &Budget,
    container: impl Fn(u16) -> bool,
    mut visit: impl FnMut(&Found<'a>) -> bool,
) {
    let Some(top) = split(data, 0, budget) else {
        return;
    };
    let mut stack: Vec<Found<'a>> = top
        .into_iter()
        .rev()
        .map(|(tag, data, off)| Found {
            parent: 0,
            tag,
            data,
            off,
            depth: 1,
            section: None,
        })
        .collect();
    while let Some(f) = stack.pop() {
        if budget.spent().is_some() {
            return;
        }
        if !visit(&f) || !container(f.tag) || f.data.is_empty() {
            continue;
        }
        let Some(kids) = split(f.data, f.off, budget) else {
            continue;
        };
        let section = match f.depth {
            1 => None,
            2 => Some(f.tag),
            _ => f.section,
        };
        stack.extend(kids.into_iter().rev().map(|(tag, data, off)| Found {
            parent: f.tag,
            tag,
            data,
            off,
            depth: f.depth.saturating_add(1),
            section,
        }));
    }
}

/// The pairs of `model.dat` and of `meta/meta.dat`, descending into every
/// container, and the patterns of `names`: what the `catalogue` command
/// prints.
pub(crate) fn pairs_of(dat: &[u8], meta: Option<&[u8]>, names: &[String]) -> [BTreeSet<String>; 3] {
    let budget = Budget::unlimited();
    let mut model = BTreeSet::new();
    walk(dat, &budget, is_container, |f| {
        model.insert(format!("({:#06X}, {:#06X})", f.parent, f.tag).replace("0X", "0x"));
        true
    });
    let mut metas = BTreeSet::new();
    if let Some(meta) = meta {
        walk(
            meta,
            &budget,
            |t| META_CONTAINERS.contains(&t),
            |f| {
                metas.insert(format!("({:#06X}, {:#06X})", f.parent, f.tag).replace("0X", "0x"));
                true
            },
        );
    }
    let entries = names
        .iter()
        .map(|n| format!("{:?}", entry_pattern(n)))
        .collect();
    [model, metas, entries]
}

/// The top record of `meta/meta.dat` (§16.1).
pub(crate) const META_TOP: u16 = 0x0064;

/// A record at file level that the catalogue does not hold: of `model.dat`,
/// or a child of the top record of `meta/meta.dat`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FileRecord {
    /// A record of `meta/meta.dat`.
    pub(crate) meta: bool,
    /// The settings section it is a child of; `None` for a child of the top
    /// record `0x01f4`.
    pub(crate) section: Option<u16>,
    pub(crate) tag: u16,
    /// The payload as read.
    pub(crate) bytes: Vec<u8>,
}

/// What [`scan`] found outside the catalogue.
#[derive(Debug, Default)]
pub(crate) struct Outside {
    /// The file-level records, in the order read.
    pub(crate) records: Vec<FileRecord>,
    /// The names of the entries that match no pattern, in archive order.
    pub(crate) entries: Vec<String>,
    /// One `Skipped` for each other record.
    pub(crate) skipped: Vec<Diagnostic>,
}

fn known(pairs: &[(u16, u16)], parent: u16, tag: u16) -> bool {
    pairs.binary_search(&(parent, tag)).is_ok()
}

/// Find what lies outside the catalogue in `dat` (`model.dat`), `meta`
/// (`meta/meta.dat`) and the entry `names`. What it finds is cut short once
/// `budget` is spent.
pub(crate) fn scan(dat: &[u8], meta: Option<&[u8]>, names: &[String], budget: &Budget) -> Outside {
    let mut out = Outside::default();
    walk(dat, budget, is_container, |f| {
        if known(MODEL_PAIRS, f.parent, f.tag) {
            return true;
        }
        let file_level = match f.depth {
            2 => Some(None),
            3 => f
                .section
                .filter(|s| SETTINGS_SECTIONS.contains(s))
                .map(Some),
            _ => None,
        };
        if let Some(section) = file_level {
            if held(f, budget).is_err() {
                return false;
            }
            out.records.push(FileRecord {
                meta: false,
                section,
                tag: f.tag,
                bytes: f.data.to_vec(),
            });
        } else if (f.depth == 1 || !READER_CHECKED.contains(&f.parent))
            && budget.reserve(SKIPPED).is_ok()
        {
            out.skipped
                .push(skipped(&format!("{:#06x} child", f.parent), f));
        }
        false
    });
    if let Some(meta) = meta {
        walk(
            meta,
            budget,
            |t| META_CONTAINERS.contains(&t),
            |f| {
                if known(META_PAIRS, f.parent, f.tag) {
                    return true;
                }
                if f.depth == 2 && f.parent == META_TOP {
                    if held(f, budget).is_err() {
                        return false;
                    }
                    out.records.push(FileRecord {
                        meta: true,
                        section: None,
                        tag: f.tag,
                        bytes: f.data.to_vec(),
                    });
                } else if budget.reserve(SKIPPED).is_ok() {
                    out.skipped.push(skipped("meta.dat", f));
                }
                false
            },
        );
    }
    out.entries = names
        .iter()
        .filter(|n| !is_known_entry(n))
        .cloned()
        .collect();
    out
}

/// The memory a `Diagnostic::Skipped` is charged as: it and its text.
pub(crate) const SKIPPED: usize = std::mem::size_of::<Diagnostic>() + 64;

/// Charge a record that is carried whole.
fn held(f: &Found<'_>, budget: &Budget) -> Result<(), crate::Error> {
    budget.reserve_of::<FileRecord>(1)?;
    budget.copy(f.data.len())
}

fn skipped(place: &str, f: &Found<'_>) -> Diagnostic {
    skipped_as(format!("unknown {place} record {:#06x}", f.tag), f)
}

fn skipped_as(class: String, f: &Found<'_>) -> Diagnostic {
    Diagnostic::Skipped {
        class,
        at: f.off.saturating_sub(6),
        bytes: f.data.len().saturating_add(6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_sorted() {
        assert!(MODEL_PAIRS.windows(2).all(|w| w[0] < w[1]));
        assert!(META_PAIRS.windows(2).all(|w| w[0] < w[1]));
        assert!(ENTRY_PATTERNS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn a_pattern_is_the_first_folder() {
        assert_eq!(entry_pattern("model.dat"), "model.dat");
        assert_eq!(entry_pattern("materials/a/b.png"), "materials/");
        assert_eq!(entry_pattern("extra/unknown.bin"), "extra/");
    }
}
