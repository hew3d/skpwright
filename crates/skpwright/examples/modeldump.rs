//! Print a model's whole typed content (`Debug`), minus what a save
//! changes by itself, for comparing two files: `modeldump a.skp > a.txt`.
fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("read");
        let mut m = skpwright::unstable::raw::RawModel::parse(&bytes).expect("parse");
        m.model_guid = None;
        m.thumbnail = None;
        m.preview = None;
        m.images.clear();
        println!("{m:#?}");
    }
}
