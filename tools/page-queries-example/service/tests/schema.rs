//! `../schema.bin` and `../schema.graphql`, which the example's page is
//! prepared against, are the schema this service publishes.
//! `PSIO_WRITE_FIXTURES=1` writes them (run this test before `recorded`,
//! whose query is compiled against the file).
//!
//! The fault this catches: a field of the service changed and the schema
//! file a page prepares against was left as it was.

use page_queries_example_service::Query;
use psio::graphql::service::published_schema;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

fn held(file: &str, bytes: &[u8]) {
    let path = format!("{DIR}/{file}");
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&path).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{file} is not what the service says: write it again (PSIO_WRITE_FIXTURES=1) and build the page again"
    );
}

#[test]
fn the_schema_files_are_the_schema_the_service_publishes() {
    let (bytes, _hash) = published_schema::<Query>().unwrap();
    let sdl = psio::graphql::to_sdl(&psio::graphql::schema_of::<Query>().unwrap());
    held("schema.bin", &bytes);
    held("schema.graphql", sdl.as_bytes());
    assert!(sdl.contains("The row's key, and its cursor: beyond 2^53."));
}
