//! Who host:crypto lets through unasked (src/unasked.rs).
//!
//! WHAT IS HELD: the two lists, each as an exact set. A caller on a list has
//! a digest signed, or a key kept, with no question to the person; so a name
//! that comes back, one more or one fewer turns its test red. (`auth-rcovr`
//! and `invite` stood in these lists when no package made either account.)
//!
//! WHAT IS NOT HELD HERE: that src/lib.rs hands these lists to the check (it
//! is built for wasm only); what the permissions plugin does with a list; and
//! the rule itself, that each name is an account made by a package the Host
//! package depends on (that is the build list's to say).

#[path = "../src/unasked.rs"]
mod unasked;

use std::collections::BTreeSet;

/// A list as a set: the check asks only whether the caller is in it.
fn set(list: Vec<String>) -> BTreeSet<String> {
    list.into_iter().collect()
}

fn only(accounts: &[&str]) -> BTreeSet<String> {
    accounts.iter().map(|account| account.to_string()).collect()
}

#[test]
fn a_digest_is_signed_unasked_for_transact_and_auth_sig_and_for_nobody_else() {
    assert_eq!(set(unasked::sign()), only(&["auth-sig", "transact"]));
}

#[test]
fn a_key_is_kept_unasked_for_auth_sig_and_for_nobody_else() {
    assert_eq!(set(unasked::import_key()), only(&["auth-sig"]));
}
