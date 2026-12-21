//! THE ROW FORMAT, HELD TO BYTES. The expected bytes were worked out with
//! another library (Python's `cryptography` and `hashlib`, from the
//! format's description in `src/seal.rs`), not with this crate: a change
//! of a domain text, of the order of what is hashed, of the key
//! derivation or of the cipher changes them.

use device_store::seal::{kept_under, open_row, seal_row, SealError, MAX_SEALED};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn secret() -> [u8; 32] {
    core::array::from_fn(|i| i as u8)
}
const TABLE: &str = "Box";
const OWN: &[u8] = b"letter 7";
const NONCE: [u8; 12] = [100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111];
const PLAIN: &[u8] = b"what the row holds";

const KEPT: &str = "a135d2a9a6171b6f91d2a008d67c08b4";
const SEALED: &str =
    "6465666768696a6b6c6d6e6fbd691dc88444de6bd0ae565e3f86cb20629990524ba893c721678be8363c016c6f15";

#[test]
fn what_a_row_is_kept_under_is_as_the_format_says() {
    assert_eq!(hex(&kept_under(&secret(), TABLE, OWN)), KEPT);
}

#[test]
fn a_sealed_row_is_as_the_format_says() {
    let kept = kept_under(&secret(), TABLE, OWN);
    let sealed = seal_row(&secret(), TABLE, &kept, PLAIN, &NONCE).unwrap();
    assert_eq!(hex(&sealed), SEALED);
    assert_eq!(open_row(&secret(), TABLE, &kept, &sealed).unwrap(), PLAIN);
}

/// A row opens under its secret, in its table, at its key, unchanged: and
/// nowhere else.
#[test]
fn a_row_opens_only_where_it_was_written() {
    let kept = kept_under(&secret(), TABLE, OWN);
    let sealed = seal_row(&secret(), TABLE, &kept, PLAIN, &NONCE).unwrap();
    let mut other_secret = secret();
    other_secret[31] ^= 1;
    assert_eq!(
        open_row(&other_secret, TABLE, &kept, &sealed),
        Err(SealError::Tampered)
    );
    assert_eq!(
        open_row(&secret(), "File", &kept, &sealed),
        Err(SealError::Tampered)
    );
    let elsewhere = kept_under(&secret(), TABLE, b"letter 8");
    assert_eq!(
        open_row(&secret(), TABLE, &elsewhere, &sealed),
        Err(SealError::Tampered)
    );
    // (A table's name and a key that run together the same way are still two places.)
    assert_eq!(
        open_row(
            &secret(),
            "Bo",
            b"xk",
            &seal_row(&secret(), "Box", b"k", PLAIN, &NONCE).unwrap()
        ),
        Err(SealError::Tampered)
    );
    for at in [
        0,
        11,
        12,
        sealed.len() - 17,
        sealed.len() - 16,
        sealed.len() - 1,
    ] {
        let mut changed = sealed.clone();
        changed[at] ^= 1;
        assert_eq!(
            open_row(&secret(), TABLE, &kept, &changed),
            Err(SealError::Tampered),
            "byte {at}"
        );
    }
    assert_eq!(
        open_row(&secret(), TABLE, &kept, &sealed[..sealed.len() - 1]),
        Err(SealError::Tampered)
    );
    assert_eq!(
        open_row(&secret(), TABLE, &kept, &[]),
        Err(SealError::Tampered)
    );
}

#[test]
fn an_empty_row_and_the_largest_row_are_sealed_and_one_byte_more_is_not() {
    let kept = kept_under(&secret(), TABLE, OWN);
    let empty = seal_row(&secret(), TABLE, &kept, &[], &NONCE).unwrap();
    assert_eq!(empty.len(), 28);
    assert_eq!(
        open_row(&secret(), TABLE, &kept, &empty).unwrap(),
        [] as [u8; 0]
    );
    let most = vec![7u8; MAX_SEALED];
    let sealed = seal_row(&secret(), TABLE, &kept, &most, &NONCE).unwrap();
    assert_eq!(open_row(&secret(), TABLE, &kept, &sealed).unwrap(), most);
    let over = vec![7u8; MAX_SEALED + 1];
    assert_eq!(
        seal_row(&secret(), TABLE, &kept, &over, &NONCE),
        Err(SealError::TooLarge)
    );
}

/// The same row of its own in two tables, or under two secrets, is kept
/// under unrelated bytes.
#[test]
fn what_a_row_is_kept_under_depends_on_the_secret_the_table_and_the_key() {
    let base = kept_under(&secret(), TABLE, OWN);
    let mut other_secret = secret();
    other_secret[0] ^= 1;
    assert_ne!(kept_under(&other_secret, TABLE, OWN), base);
    assert_ne!(kept_under(&secret(), "File", OWN), base);
    assert_ne!(kept_under(&secret(), TABLE, b"letter 8"), base);
    assert_ne!(kept_under(&secret(), "Bo", b"xletter 7"), base);
}
