//! The schema file a view's queries are prepared against
//! (`api/schema.bin`, `nft_client_api::live::SCHEMA`) is the schema the
//! plugin answers by. Change a field of the plugin's live schema and this
//! fails until the file is written again (`PSIO_WRITE_FIXTURES=1`); then
//! every query that no longer fits fails where it is prepared.
//!
//! The file's bytes carry no descriptions. What the plugin says of its
//! types, fields and resolver (their `///` lines) is published as text
//! beside it, `api/schema.graphql`: the same schema in the schema
//! definition language. Change a description and the second test fails
//! until the text is written again.

use nft_client_plugin::query::Root;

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
    // The bytes built into the interface crate are the file's.
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_none() {
        assert_eq!(nft_client_plugin::api::live::SCHEMA, bytes);
    }
    println!(
        "{}",
        psio::graphql::to_sdl(&psio::graphql::GqlSchema::from_bytes(&bytes).unwrap())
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
    // The text is for the published schema (the bytes the first test holds
    // the file to): a schema loaded from them and given the text writes
    // the text again.
    let (bytes, _hash) = psio::graphql::service::published_schema::<Root>().unwrap();
    let mut loaded = psio::graphql::GqlSchema::from_bytes(&bytes).unwrap();
    loaded.describe(&file).unwrap();
    assert_eq!(psio::graphql::to_sdl(&loaded), file);
    // EVERY TYPE AND EVERY FIELD IS DESCRIBED: what it is and who may
    // select it is published with it. (The root is the query itself.)
    let mut fields = 0;
    for (index, object) in loaded.objects.iter().enumerate() {
        assert!(
            index == loaded.query as usize
                || object.description.as_deref().is_some_and(|d| !d.is_empty()),
            "the type {} has no description",
            object.name
        );
        for field in object.slots.iter().flatten() {
            fields += 1;
            assert!(
                field.description.as_deref().is_some_and(|d| !d.is_empty()),
                "{}.{} has no description",
                object.name,
                field.name
            );
        }
    }
    // (`mine`; the six of `Mine`, the three of `Held`, the four of `Offer`.)
    assert_eq!(fields, 14, "{file}");
    println!("{file}");
}
