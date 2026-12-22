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

/// `bob` is before `tokens` by the alphabet and after it by the number: a
/// map is written by the number.
#[test]
fn a_map_keyed_by_accounts_is_written_in_the_order_of_their_numbers() {
    let (bob, tokens) = (both("bob").0, both("tokens").0);
    let map: BTreeMap<Plugin, bool> = [(bob, true), (tokens, false)].into();
    let by_number: Vec<(Plugin, bool)> = vec![(tokens, false), (bob, true)];
    assert_eq!(psio::to_pssz(&map), psio::to_pssz(&by_number));
}
