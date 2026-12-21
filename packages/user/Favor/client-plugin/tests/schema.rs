//! AN API PIN, AND NOTHING MORE. These two tests say that the published
//! files are the ones the plugin's code makes now, so that a change of the
//! plugin's live schema or of its descriptions is made on purpose, with
//! the files written again in the same change. They test no behaviour and
//! cannot tell a right schema from a wrong one: what the fields answer is
//! held in `tests/live.rs`.
//!
//! The schema file a view's queries are prepared against
//! (`api/schema.bin`, `favor_client_api::live::SCHEMA`) is the schema the
//! plugin answers by. Change a field of the plugin's live schema and this
//! fails until the file is written again (`PSIO_WRITE_FIXTURES=1`); then
//! every query that no longer fits fails where it is prepared: the
//! terminal view does not build.
//!
//! The file's bytes carry no descriptions. What the plugin says of its
//! types, fields and resolvers (their `///` lines) is published as text
//! beside it, `api/schema.graphql`. Change a description and the second
//! test fails until the text is written again.

use favor_client_plugin::query::Root;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/api/schema.bin");
const TEXT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/api/schema.graphql");

#[test]
fn the_schema_file_is_the_schema_the_plugin_answers_by() {
    let (bytes, _hash) = psio::graphql::service::published_schema::<Root>().unwrap();
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(FILE, &bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(FILE).expect("api/schema.bin (PSIO_WRITE_FIXTURES=1 writes it)"),
        bytes,
        "the plugin's live schema changed: write the file again and build the views again"
    );
}

#[test]
fn the_schema_text_says_what_the_plugin_says_of_its_schema() {
    let sdl = psio::graphql::to_sdl(&psio::graphql::schema_of::<Root>().unwrap());
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(TEXT, &sdl).unwrap();
    }
    let file = std::fs::read_to_string(TEXT)
        .expect("api/schema.graphql (PSIO_WRITE_FIXTURES=1 writes it)");
    assert_eq!(
        file, sdl,
        "what the plugin says of its schema changed: write the text again"
    );
    // The text is for the published schema: a schema loaded from the
    // file's bytes and given the text writes the text again.
    let (bytes, _hash) = psio::graphql::service::published_schema::<Root>().unwrap();
    let mut loaded = psio::graphql::GqlSchema::from_bytes(&bytes).unwrap();
    loaded.describe(&file).unwrap();
    assert_eq!(psio::graphql::to_sdl(&loaded), file);
    // Every field of the root is described.
    let root = &loaded.objects[loaded.query as usize];
    for field in root.slots.iter().flatten() {
        assert!(
            field.description.as_deref().is_some_and(|d| !d.is_empty()),
            "{} has no description",
            field.name
        );
    }
}
