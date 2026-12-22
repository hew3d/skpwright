//! `Release` (design D3): the one target selector, with its lists,
//! names, `Display` and `FromStr`.

use skpwright::{Container, ErrorKind, Release};

const NAMES: [&str; 21] = [
    "3", "4", "5", "6", "7", "8", "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020",
    "2021", "2022", "2023", "2024", "2025", "2026", "2027",
];

#[test]
fn all_holds_the_21_releases_oldest_first() {
    assert_eq!(Release::ALL.len(), 21);
    let names: Vec<&str> = Release::ALL.iter().map(|r| r.name()).collect();
    assert_eq!(names, NAMES);
    assert!(Release::ALL.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn stream_and_archive_split_all() {
    assert_eq!(Release::STREAM.len(), 14);
    assert_eq!(Release::ARCHIVE.len(), 7);
    let joined: Vec<Release> = Release::STREAM
        .into_iter()
        .chain(Release::ARCHIVE)
        .collect();
    assert_eq!(joined, Release::ALL.to_vec());
}

#[test]
fn stream_releases_write_the_stream_container() {
    for r in Release::STREAM {
        assert_eq!(r.container(), Container::Stream, "{r}");
    }
    assert_eq!(Release::STREAM[0], Release::R3);
    assert_eq!(Release::STREAM[13], Release::R2020);
}

#[test]
fn archive_releases_write_the_archive_container() {
    for r in Release::ARCHIVE {
        assert_eq!(r.container(), Container::Archive, "{r}");
    }
    assert_eq!(Release::ARCHIVE[0], Release::R2021);
    assert_eq!(Release::ARCHIVE[6], Release::R2027);
}

#[test]
fn latest_is_2027_and_the_last_of_all() {
    assert_eq!(Release::LATEST, Release::R2027);
    assert_eq!(Release::ALL.last(), Some(&Release::LATEST));
}

#[test]
fn name_and_display_agree() {
    for r in Release::ALL {
        assert_eq!(r.to_string(), r.name());
        assert_eq!(format!("{r}"), r.name());
    }
    assert_eq!(Release::R3.name(), "3");
    assert_eq!(Release::R2013.name(), "2013");
    assert_eq!(Release::R2027.name(), "2027");
}

#[test]
fn from_str_round_trips_every_name() {
    for r in Release::ALL {
        assert_eq!(r.name().parse::<Release>().unwrap(), r);
    }
}

#[test]
fn from_str_accepts_exactly_the_21_names() {
    for bad in [
        "", "0", "1", "2", "9", "12", "13", "17", "03", "+2017", " 2017", "2017 ", "2017\n",
        "2012", "2028", "20170", "R2017", "2017.0", "-3", "٣",
    ] {
        let err = bad.parse::<Release>().unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnsupportedRelease, "{bad:?}");
        assert_eq!(
            err.to_string(),
            format!("unknown release \"{bad}\""),
            "{bad:?}"
        );
    }
}

#[test]
fn of_name_maps_numbers_to_releases() {
    assert_eq!(Release::of_name(3), Some(Release::R3));
    assert_eq!(Release::of_name(8), Some(Release::R8));
    assert_eq!(Release::of_name(2013), Some(Release::R2013));
    assert_eq!(Release::of_name(2020), Some(Release::R2020));
    assert_eq!(Release::of_name(2021), Some(Release::R2021));
    assert_eq!(Release::of_name(2027), Some(Release::R2027));
    for n in [0, 1, 2, 9, 13, 2012, 2028] {
        assert_eq!(Release::of_name(n), None, "{n}");
    }
}

#[test]
fn of_name_agrees_with_all() {
    for r in Release::ALL {
        let n: u32 = r.name().parse().unwrap();
        assert_eq!(Release::of_name(n), Some(r));
    }
}

#[test]
fn releases_are_copy_eq_ord_and_hash() {
    use std::collections::HashSet;
    let set: HashSet<Release> = Release::ALL.into_iter().collect();
    assert_eq!(set.len(), 21, "each release appears once");
    assert!(Release::R2017 < Release::R2018);
    assert!(Release::R8 < Release::R2013);
}

#[test]
fn the_constants_have_their_names() {
    let pairs = [
        (Release::R3, "3"),
        (Release::R4, "4"),
        (Release::R5, "5"),
        (Release::R6, "6"),
        (Release::R7, "7"),
        (Release::R8, "8"),
        (Release::R2013, "2013"),
        (Release::R2014, "2014"),
        (Release::R2015, "2015"),
        (Release::R2016, "2016"),
        (Release::R2017, "2017"),
        (Release::R2018, "2018"),
        (Release::R2019, "2019"),
        (Release::R2020, "2020"),
        (Release::R2021, "2021"),
        (Release::R2022, "2022"),
        (Release::R2023, "2023"),
        (Release::R2024, "2024"),
        (Release::R2025, "2025"),
        (Release::R2026, "2026"),
        (Release::R2027, "2027"),
    ];
    for (r, n) in pairs {
        assert_eq!(r.name(), n);
    }
}
