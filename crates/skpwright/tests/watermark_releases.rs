//! One watermark across every container: `style-wm-pos-9.skp`, written
//! by SketchUp Make 2017, its saves as releases 7 to 2016, the web app's
//! save of it (the 2026 container, which releases 2021 to 2025 share),
//! and what the 2026 writer makes of each. Every one holds the same
//! watermark apart from the web app's own "SketchUp" overlay.

mod common;

use skpwright::{Container, Document, Model, Watermark};

const RELEASES: [&str; 6] = ["7", "8", "2013", "2014", "2015", "2016"];

/// The watermarks of the view that a person added.
fn own(m: &Model) -> Vec<Watermark> {
    common::own_watermarks(&m.watermarks)
}

/// The watermark with the one setting that varies between the stream
/// container's saves left out: the time its image was loaded.
fn settings(w: &Watermark) -> Watermark {
    Watermark {
        time: 0,
        ..w.clone()
    }
}

#[test]
fn one_watermark_reads_alike_in_every_release_and_in_the_2026_container() {
    let base = common::model("pairs/make2017/style-wm-pos-9.skp");
    let expected = own(&base);
    assert_eq!(expected.len(), 1, "the file holds one watermark of its own");
    assert!(expected[0].image_bytes.is_some());

    let mut others = vec![(
        "pairs/make2017-web/d17-wm-pos-9.skp".to_string(),
        Container::Zip,
    )];
    for r in RELEASES {
        others.push((
            format!("pairs/make2017-older/style-wm-pos-9-{r}.skp"),
            Container::Stream,
        ));
    }
    for (name, container) in others {
        let m = common::model(&name);
        assert_eq!(m.container, container, "{name}");
        let got = own(&m);
        assert_eq!(got.len(), 1, "{name}");
        assert_eq!(settings(&got[0]), settings(&expected[0]), "{name}");
        // The web app lists it in the active style as well; the stream
        // container's saved style is unchanged, the view alone holds it.
        let active = m.active_style.unwrap_or(0);
        let in_style = m.styles[active]
            .watermarks
            .iter()
            .any(|w| settings(w) == settings(&expected[0]));
        assert_eq!(in_style, container == Container::Zip, "{name}: style");
    }
}

#[test]
fn the_2026_writer_keeps_the_watermark_of_every_release() {
    let mut names = vec!["pairs/make2017/style-wm-pos-9.skp".to_string()];
    for r in RELEASES {
        names.push(format!("pairs/make2017-older/style-wm-pos-9-{r}.skp"));
    }
    let expected = own(&common::model(&names[0]));
    for name in names {
        let m = common::model(&name);
        let bytes = Document::from_model(&m)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .write()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let b = Model::parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(b.container, Container::Zip, "{name}");
        let got = own(&b);
        assert_eq!(got.len(), 1, "{name}");
        assert_eq!(settings(&got[0]), settings(&expected[0]), "{name}");
    }
}
