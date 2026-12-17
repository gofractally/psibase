//! The schema file a view's queries are prepared against
//! (`api/schema.bin`, `profiles_client_api::live::SCHEMA`) is the schema
//! the plugin answers by. Change a field of the plugin's live schema and
//! this fails until the file is written again (`PSIO_WRITE_FIXTURES=1`);
//! then every query that no longer fits fails where it is prepared: the
//! terminal view does not build, the page's build stops.

use profiles_client_plugin::query::Root;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/api/schema.bin");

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
