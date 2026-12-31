use explorer_client_plugin::live::Root;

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
        "the plugin's schema changed: write the file again and build the page again"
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
    let (bytes, _hash) = psio::graphql::service::published_schema::<Root>().unwrap();
    let mut loaded = psio::graphql::GqlSchema::from_bytes(&bytes).unwrap();
    loaded.describe(&file).unwrap();
    assert_eq!(psio::graphql::to_sdl(&loaded), file);
    let root = &loaded.objects[loaded.query as usize];
    for field in root.slots.iter().flatten() {
        assert!(
            field.description.as_deref().is_some_and(|d| !d.is_empty()),
            "{} has no description",
            field.name
        );
    }
}
