//! The reader and the App Store agree on how long a `psibase.json` is.

use app_reader::MOST_MANIFEST_BYTES;

const STORE: &str = include_str!("../../../packages/user/AppStore/query-service/src/listing.rs");

/// A whole number as the store's source may write it, read as the
/// compiler reads it: products (`16 * 1024`) before shifts (`1 << 14`),
/// shifts from the left, `_` between digits.
fn whole(written: &str) -> usize {
    let product = |factors: &str| -> usize {
        factors
            .split('*')
            .map(|digits| {
                digits
                    .trim()
                    .replace('_', "")
                    .parse::<usize>()
                    .unwrap_or_else(|_| {
                        panic!("MAX_MANIFEST is whole numbers multiplied or shifted: {written}")
                    })
            })
            .product()
    };
    let mut shifted = written.split("<<").map(product);
    let first = shifted.next().expect("a split gives one part at least");
    shifted.fold(first, |so_far, by| so_far << by)
}

/// What the store's source says the most is, wherever the line stands
/// and whatever follows its `;`.
fn most(source: &str) -> usize {
    let said = source
        .lines()
        .find_map(|line| line.trim().strip_prefix("pub const MAX_MANIFEST: u64 = "))
        .and_then(|rest| rest.split_once(';'))
        .map(|(value, _)| value)
        .expect("the App Store says the most bytes of a psibase.json it reads: MAX_MANIFEST");
    whole(said)
}

/// THE MOST A `psibase.json` COMES TO IS THE MOST THE APP STORE READS OF
/// ONE. The store's number is taken from its own source, so the two
/// cannot part: a longer file would list an app with no dependencies.
/// (What is held is the number, however the store writes it. That the
/// store bounds `psibase.json` by it is the store's own to keep.)
#[test]
fn a_manifest_is_at_most_what_the_app_store_reads() {
    assert_eq!(MOST_MANIFEST_BYTES, most(STORE));
}

/// The store's number is read however it is written, and as the compiler
/// reads it: `1 << 13 * 2` is 1 << 26.
#[test]
fn a_whole_number_is_read_as_the_source_writes_it() {
    for written in [
        "16384",
        "16_384",
        " 1 << 14 ",
        "16 * 1024",
        "2 * 1 << 13",
        "1 << 7 << 7",
    ] {
        assert_eq!(whole(written), 16_384, "{written}");
    }
    assert_eq!(whole("1 << 13 * 2"), 1 << 26);
    assert_eq!(
        most("mod listing {\n    pub const MAX_MANIFEST: u64 = 16_384; // bytes\n}\n"),
        16_384
    );
}
