//! The reader and the App Store agree on how long a `psibase.json` is.

use app_reader::MOST_MANIFEST_BYTES;

const STORE: &str = include_str!("../../../packages/user/AppStore/query-service/src/listing.rs");

/// A whole number as the store's source may write it: `16`, `16_384`, or
/// one shifted (`1 << 14`).
fn whole(written: &str) -> usize {
    let number = |digits: &str| {
        digits
            .trim()
            .replace('_', "")
            .parse::<usize>()
            .unwrap_or_else(|_| {
                panic!("MAX_MANIFEST is whole numbers multiplied or shifted: {written}")
            })
    };
    match written.split_once("<<") {
        Some((of, by)) => number(of) << number(by),
        None => number(written),
    }
}

/// THE MOST A `psibase.json` COMES TO IS THE MOST THE APP STORE READS OF
/// ONE. The store's number is taken from its own source, so the two
/// cannot part: a longer file would list an app with no dependencies.
/// (What is held is the number, however the store writes it. That the
/// store bounds `psibase.json` by it is the store's own to keep.)
#[test]
fn a_manifest_is_at_most_what_the_app_store_reads() {
    let said = STORE
        .lines()
        .find_map(|line| line.trim().strip_prefix("pub const MAX_MANIFEST: u64 = "))
        .and_then(|rest| rest.split_once(';'))
        .map(|(value, _)| value)
        .expect("the App Store says the most bytes of a psibase.json it reads: MAX_MANIFEST");
    assert_eq!(MOST_MANIFEST_BYTES, said.split('*').map(whole).product());
}

/// The store's number is read however it is written.
#[test]
fn a_whole_number_is_read_as_the_source_writes_it() {
    for written in ["16384", "16_384", " 1 << 14 "] {
        assert_eq!(whole(written), 16_384, "{written}");
    }
    assert_eq!("16 * 1024".split('*').map(whole).product::<usize>(), 16_384);
}
