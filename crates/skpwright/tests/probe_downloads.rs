//! The web app's downloads in `probes/` that two statements of the
//! specification cite: which edges a curve record names as its ends does not
//! decide whether an arc off its chain is dropped (§17.5), and the direction
//! of the member edges does not decide the pair (§16.4). Each is read against
//! its manifest entry.

mod common;

use std::path::PathBuf;

use common::sha256;
use skpwright::{Entities, Model};

/// The download a manifest entry names, read whole.
fn download(name: &str) -> Model {
    let probes = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../probes");
    let text = std::fs::read_to_string(probes.join("manifest.json")).expect("the manifest");
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("json");
    let entry = manifest["probes"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no probe {name} in probes/manifest.json"));
    let web = &entry["observations"]["web"];
    let save = web["save_file"].as_str().expect("a committed download");
    let bytes = std::fs::read(probes.join(save)).expect("the download");
    assert_eq!(web["save_sha256"], sha256(&bytes).as_str(), "{save}");
    let model = Model::parse(&bytes).expect("a readable download");
    assert!(!model.read_in_part(), "{save}: {:?}", model.diagnostics());
    model
}

#[test]
fn an_arc_off_its_chain_is_dropped_whichever_edges_are_named() {
    for name in ["p17-far-end-ends-latest", "p17-far-end-picked-latest"] {
        let m = download(name);
        assert_eq!(m.edges(Entities::Root).count(), 4, "{name}");
        assert_eq!(m.vertices(Entities::Root).count(), 5, "{name}");
        assert_eq!(m.curves(Entities::Root).count(), 0, "{name}");
    }
}

/// The member edges of each curve of the figure's definition, by persistent
/// id, in chain order.
fn figure_curves(m: &Model) -> Vec<(u32, Vec<u32>)> {
    let figure = m
        .definitions()
        .filter_map(|id| m.definition(id))
        .find(|d| d.name() == "Chris")
        .expect("the figure");
    m.curves(figure.entities())
        .map(|id| {
            let curve = m.curve(id).expect("a curve");
            let edges = curve.edges().into_iter();
            let edges = edges.map(|e| m.edge(e).expect("an edge").persistent_id());
            (curve.persistent_id(), edges.collect())
        })
        .collect()
}

#[test]
fn the_web_app_keeps_the_ends_a_curve_names_in_either_order() {
    let before = figure_curves(&download("curve-ends-before-latest"));
    let after = figure_curves(&download("curve-ends-after-latest"));
    assert_eq!(before.len(), 88);
    assert_eq!(after.len(), 88);
    // (curve, members, the end named first before and last after, the other)
    for (pid, members, first, last) in [
        (3372, 9, 3369, 3932),
        (3770, 14, 3785, 3838),
        (3806, 6, 4010, 4012),
    ] {
        for (curves, ends) in [(&before, [first, last]), (&after, [last, first])] {
            let (_, edges) = curves.iter().find(|c| c.0 == pid).expect("the curve");
            assert_eq!(edges.len(), members, "curve {pid}");
            assert_eq!(
                [edges[0], edges[members - 1]],
                ends,
                "curve {pid}: the named ends"
            );
        }
    }
}
