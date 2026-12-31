//! The reader and the App Store agree on how long a `psibase.json` is.

use app_reader::MOST_MANIFEST_BYTES;

const STORE: &str = include_str!("../../../packages/user/AppStore/query-service/src/listing.rs");

/// THE MOST A `psibase.json` COMES TO IS THE MOST THE APP STORE READS OF
/// ONE. The store's number is taken from its own source, so the two
/// cannot part: a longer file would list an app with no dependencies.
#[test]
fn a_manifest_is_at_most_what_the_app_store_reads() {
    let said = STORE
        .lines()
        .find_map(|line| line.strip_prefix("pub const MAX_MANIFEST: u64 = "))
        .and_then(|rest| rest.strip_suffix(';'))
        .expect("the App Store says the most bytes of a psibase.json it reads: MAX_MANIFEST");
    let most: usize =
        said.split('*')
            .map(|factor| {
                factor.trim().parse::<usize>().unwrap_or_else(|_| {
                    panic!("MAX_MANIFEST is a product of whole numbers: {said}")
                })
            })
            .product();
    assert_eq!(MOST_MANIFEST_BYTES, most);
}
