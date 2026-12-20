//! The schema file a view's queries are prepared against
//! (`api/schema.bin`) is the schema
//! the plugin answers by. Change a field of the plugin's live schema and
//! this fails until the file is written again (`PSIO_WRITE_FIXTURES=1`);
//! then every query that no longer fits fails where it is prepared: the
//! terminal view's build stops.
//!
//! The file's bytes carry no descriptions. What the plugin says of its
//! types, fields and resolvers (their `///` lines) is published as text
//! beside it, `api/schema.graphql`: the same schema in the schema
//! definition language, which a reader gives to a schema loaded from the
//! bytes (`GqlSchema::describe`, psio's `describeSchema`). Change a
//! description and the second test fails until the text is written again.

use ethereum_client_plugin::live::Root;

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
    // Every field is described: the root's, and each type's.
    for object in &loaded.objects {
        for field in object.slots.iter().flatten() {
            assert!(
                field.description.as_deref().is_some_and(|d| !d.is_empty()),
                "{}.{} has no description",
                object.name,
                field.name
            );
        }
    }
    println!("{file}");
}

/// The fault this catches: a module that traps when its host asks for its
/// interface (the packed schema `export!` makes of the interfaces and the
/// tables): every call and every live query of a page is then answered
/// "unreachable", and no native test of a method sees it.
#[test]
fn the_module_says_its_interface_without_failing() {
    assert!(!ethereum_client_plugin::__schema().is_empty());
}
