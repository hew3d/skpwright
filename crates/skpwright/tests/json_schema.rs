//! `api/skpwright.schema.json` is what the tables of the JSON container say.
//! `SKPWRIGHT_UPDATE_JSON_SCHEMA=1` writes it anew.
#![cfg(feature = "unstable")]

#[test]
fn the_committed_schema_is_the_tables() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../api/skpwright.schema.json"
    );
    let schema = skpwright::unstable::json_schema();
    if std::env::var_os("SKPWRIGHT_UPDATE_JSON_SCHEMA").is_some() {
        std::fs::write(path, &schema).unwrap();
    }
    let held = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        held.replace("\r\n", "\n") == schema,
        "api/skpwright.schema.json is stale: run this test with \
         SKPWRIGHT_UPDATE_JSON_SCHEMA=1"
    );
}
