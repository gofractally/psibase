//! The schema file a view's queries are prepared against
//! (`api/schema.bin`, `producers_client_api::live::SCHEMA`) is the schema
//! the plugin answers by; and that is the query service's, whose own test
//! holds what it publishes to the same file
//! (`../query-service/src/tests.rs`, on a chain). Change a field of the
//! records both are made of (`../query-service/src/views.rs`) or of either
//! root and one of the two fails until the roots agree and the file is
//! written again (`PSIO_WRITE_FIXTURES=1`, this test); then every query
//! that no longer fits fails where it is prepared: the plugin's own four
//! (`src/fill.rs`) do not build, a terminal view does not build, a page's
//! build stops.
//!
//! (The plugin's own four queries are compiled against the file, so the
//! file is written before a query of `src/fill.rs` is changed to select
//! what the file does not have yet.)
//!
//! The file's bytes carry no descriptions. What the plugin says of its
//! types, fields and resolvers (their `///` lines) is published as text
//! beside it, `api/schema.graphql`: the same schema in the schema
//! definition language. Change a description and the second test fails
//! until the text is written again.

use producers_client_plugin::query::Query;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/api/schema.bin");
const TEXT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/api/schema.graphql");

#[test]
fn the_schema_file_is_the_schema_the_plugin_answers_by() {
    let (bytes, _hash) = psio::graphql::service::published_schema::<Query>().unwrap();
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(FILE, &bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(FILE).expect("api/schema.bin (PSIO_WRITE_FIXTURES=1 writes it)"),
        bytes,
        "the plugin's schema changed: write the file again and build the views again"
    );
    // (What a view is built against is what the test read.)
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_none() {
        assert_eq!(producers_client_plugin::api::live::SCHEMA, bytes);
    }
}

#[test]
fn the_schema_text_says_what_the_plugin_says_of_its_schema() {
    let sdl = psio::graphql::to_sdl(&psio::graphql::schema_of::<Query>().unwrap());
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(TEXT, &sdl).unwrap();
    }
    let file = std::fs::read_to_string(TEXT)
        .expect("api/schema.graphql (PSIO_WRITE_FIXTURES=1 writes it)");
    assert_eq!(
        file, sdl,
        "what the plugin says of its schema changed: write the text again"
    );
    // The text is for the published schema (the bytes the first test holds
    // the file to): a schema loaded from them and given the text writes
    // the text again.
    let (bytes, _hash) = psio::graphql::service::published_schema::<Query>().unwrap();
    let mut loaded = psio::graphql::GqlSchema::from_bytes(&bytes).unwrap();
    loaded.describe(&file).unwrap();
    assert_eq!(psio::graphql::to_sdl(&loaded), file);
    // Every field of the root is described.
    let root = &loaded.objects[loaded.query as usize];
    let mut fields = 0;
    for field in root.slots.iter().flatten() {
        fields += 1;
        assert!(
            field.description.as_deref().is_some_and(|d| !d.is_empty()),
            "{} has no description",
            field.name
        );
    }
    assert_eq!(fields, 14, "the root's fields");
}
