//! The account number of the plugin runtime
//! (`psibase_client_plugin::AccountNumber`) is the chain crate's
//! (`psibase::AccountNumber`) wherever psio writes one: packed, in JSON, as
//! a key and in a schema.
//!
//! The runtime cannot link the `psibase` crate (see its `names`), so the
//! two are declared apart, in the same words. This crate links both, and
//! holds one to the other here.

use psibase::AccountNumber as Chain;
use psibase_client_plugin::AccountNumber as Plugin;
use psio::pssz::schema_ir::schema_for;
use std::collections::BTreeMap;

/// The empty text (the null account), a short name, a numbered account,
/// a name with a digit first (an account's text like any other), two
/// names of the longest length there is (24: too long for a number that
/// gives the name back, so hashed), the last numbered account of one, and
/// a short name that is hashed all the same.
const NAMES: [&str; 9] = [
    "",
    "alice",
    "alice+3",
    "1alice",
    "a-very-long-account-name",
    "abcdefghijklmnopqrstuvwx",
    "a-very-long-account-name+255",
    "tkcghsrbh",
    "tokens",
];

/// No account's text: a capital, a hyphen first, a hyphen last, a doubled
/// hyphen, a numbered account that is none, a `#` text of no number, and a
/// name one longer than the longest.
const REFUSED: [&str; 7] = [
    "Alice",
    "-alice",
    "alice-",
    "a--b",
    "alice+0",
    "#nothing",
    "abcdefghijklmnopqrstuvwxy",
];

fn both(name: &str) -> (Plugin, Chain) {
    let chain = Chain::from_exact(name).expect("the text of an account");
    (Plugin::new(chain.value), chain)
}

#[test]
fn the_runtimes_account_number_is_the_chain_crates_wherever_psio_writes_one() {
    for name in NAMES {
        let (plugin, chain) = both(name);
        let packed = psio::to_pssz(&chain);
        assert_eq!(
            (psio::to_pssz(&plugin), psio::from_pssz::<Plugin>(&packed)),
            (packed.clone(), Ok(plugin)),
            "{name:?}"
        );
        let text = psio::to_ijson(&chain);
        assert_eq!(psio::to_ijson(&plugin), text, "{name:?}");
        assert_eq!(
            psio::from_ijson::<Plugin>(&text).ok(),
            Some(plugin),
            "{name:?}"
        );
        assert_eq!(
            psio::key::to_key(&plugin),
            psio::key::to_key(&chain),
            "{name:?}"
        );
    }
    // What is no account's text is no number, for either.
    for name in REFUSED {
        let text = format!("\"{name}\"");
        assert_eq!(
            (
                psio::from_ijson::<Plugin>(&text).ok(),
                psio::from_ijson::<Chain>(&text).ok()
            ),
            (None, None),
            "{name}"
        );
    }
    assert_eq!(
        schema_for::<Plugin>().ok(),
        Some(schema_for::<Chain>().expect("the chain crate's schema"))
    );
}

/// AT THE EDGES OF THE NUMBER the two are one as well: the numbers 1 to
/// 255, which have no name (the numbered accounts of the null account), the
/// numbers around them, the first hashed number, and the largest there is.
#[test]
fn the_two_are_one_at_the_edges_of_the_number() {
    let edges = [256, 257, 1 << 63, (1 << 63) | 5, u64::MAX - 255, u64::MAX];
    for n in (1..=255u64).chain(edges) {
        let (plugin, chain) = (Plugin::new(n), Chain::new(n));
        let text = psio::to_ijson(&chain);
        assert_eq!(
            (
                psio::to_ijson(&plugin),
                psio::from_ijson::<Plugin>(&text).ok(),
                psio::from_ijson::<Chain>(&text).ok()
            ),
            (text.clone(), Some(plugin), Some(chain)),
            "{n}"
        );
        assert_eq!(psio::to_pssz(&plugin), psio::to_pssz(&chain), "{n}");
    }
}

/// What is no number to the chain crate is none to the runtime: JSON that
/// is not a text, the `#` text of 0 (the null account has the empty text
/// and no other), a numbered account of nothing, and bytes that are one
/// short of eight or one over.
#[test]
fn what_is_no_number_to_one_is_none_to_the_other() {
    for json in [
        "5",
        "[\"alice\"]",
        "{}",
        "true",
        "null",
        "\"#aaaaaaaaaaaaa\"",
        "\"+5\"",
        "\"alice+256\"",
        "\"alice+05\"",
    ] {
        assert_eq!(
            (
                psio::from_ijson::<Plugin>(json).ok(),
                psio::from_ijson::<Chain>(json).ok()
            ),
            (None, None),
            "{json}"
        );
    }
    let read = |length: usize| {
        let bytes = vec![1u8; length];
        (
            psio::from_pssz::<Plugin>(&bytes).ok().map(|n| n.value),
            psio::from_pssz::<Chain>(&bytes).ok().map(|n| n.value),
        )
    };
    let eight = Some(0x0101_0101_0101_0101);
    assert_eq!(
        (read(7), read(8), read(9)),
        ((None, None), (eight, eight), (None, None))
    );
}

/// A MAP KEYED BY ACCOUNTS, ONE READABLE, ONE HASHED AND A NUMBERED ONE
/// OF THE HASHED NAME, IS ONE MAP FOR BOTH CRATES: what the runtime's
/// type writes, packed and as text, is what the chain crate's writes,
/// byte for byte and so in the same order (by the numbers: the test
/// below); and each reads what the other wrote.
#[test]
fn a_map_of_a_hashed_and_a_readable_account_is_written_and_read_alike_by_both() {
    let names = [
        ("tokens", false),
        ("a-very-long-account-name", true),
        ("a-very-long-account-name+255", false),
    ];
    let plugin: BTreeMap<Plugin, bool> = names.map(|(name, flag)| (both(name).0, flag)).into();
    let chain: BTreeMap<Chain, bool> = names.map(|(name, flag)| (both(name).1, flag)).into();
    let (packed, text) = (psio::to_pssz(&plugin), psio::to_ijson(&plugin));
    assert_eq!(
        (psio::to_pssz(&chain), psio::to_ijson(&chain)),
        (packed.clone(), text.clone())
    );
    assert_eq!(
        (
            psio::from_pssz::<BTreeMap<Chain, bool>>(&packed).ok(),
            psio::from_ijson::<BTreeMap<Chain, bool>>(&text).ok(),
            psio::from_pssz::<BTreeMap<Plugin, bool>>(&psio::to_pssz(&chain)).ok(),
            psio::from_ijson::<BTreeMap<Plugin, bool>>(&psio::to_ijson(&chain)).ok()
        ),
        (
            Some(chain.clone()),
            Some(chain),
            Some(plugin.clone()),
            Some(plugin)
        )
    );
}

/// `bob` is before `tokens` by the alphabet and after it by the number: a
/// map is written by the number.
#[test]
fn a_map_keyed_by_accounts_is_written_in_the_order_of_their_numbers() {
    let (bob, tokens) = (both("bob").0, both("tokens").0);
    let map: BTreeMap<Plugin, bool> = [(bob, true), (tokens, false)].into();
    let by_number: Vec<(Plugin, bool)> = vec![(tokens, false), (bob, true)];
    assert_eq!(psio::to_pssz(&map), psio::to_pssz(&by_number));
}
