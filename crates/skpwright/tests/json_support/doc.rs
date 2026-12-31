//! Hand-written documents.

use skpwright::{ErrorKind, Model};

pub const SCHEMA: &str = r#""skpwright":{"schema":1}"#;

/// A document of schema 1 with these members.
pub fn doc(members: &str) -> String {
    format!("{{{SCHEMA},{members}}}")
}

pub const RED: &str = r#"{"id":"red","name":"Red","color":{"r":200,"g":30,"b":30,"a":255}}"#;
pub const WALLS: &str = r#"{"id":"walls","name":"Walls"}"#;
pub const VERTICES: &str = concat!(
    r#"[{"id":"a","point":[0,0,0]},"#,
    r#"{"id":"b","point":[10,0,0]},"#,
    r#"{"id":"c","point":[0,10,0]}]"#
);

/// One run of the model's own entities with three vertices and one face,
/// the face holding `face` besides its id.
pub fn run(face: &str) -> String {
    format!(
        r#""geometry":[{{"within":"root","vertices":{VERTICES},"faces":[{{"id":"f",{face}}}]}}]"#
    )
}

pub const RING: &str = r#""outer":["a","b","c"],"holes":[]"#;

pub fn load(text: &str) -> Model {
    Model::from_json(text)
        .unwrap_or_else(|e| panic!("{e}: {text:.300}"))
        .model
}

/// The text is refused, and the message starts with `path`.
pub fn refused(text: &str, path: &str) {
    match Model::from_json(text) {
        Ok(_) => panic!("loaded: {text}"),
        Err(e) => {
            assert_eq!(e.kind(), ErrorKind::InvalidInput, "{e}: {text}");
            assert!(e.to_string().starts_with(path), "{path}: {e}");
        }
    }
}
