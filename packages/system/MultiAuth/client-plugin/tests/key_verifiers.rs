//! THE CLIENT RUNTIME'S LIST OF KEY VERIFIERS IS THE LIBRARY'S TABLE.
//!
//! `psibase_client_plugin::host::KEY_VERIFIERS` is what no evidence may
//! name: the accounts that check the signatures of accounts' keys. The
//! library's table says which accounts those are (`psibase::verifier`: the
//! allowed verifiers of every key type). The runtime links no chain crate,
//! so it writes the names out; this crate links both, so the two are held
//! equal here.
//!
//! THE FAULT THIS CATCHES: a name in the list that the table does not have
//! (as `verify-sig` was: no package holds code under it), or a verifier of
//! the table missing from the list, so that evidence could name it.

use psibase_client_plugin::account;
use psibase_client_plugin::host::KEY_VERIFIERS;

#[test]
fn the_runtimes_key_verifiers_are_the_tables_and_no_other() {
    let mut table: Vec<String> = Vec::new();
    for key_type in psibase::KEY_TYPES {
        for verifier in key_type.allowed_verifiers() {
            let name = verifier.to_string();
            if !table.contains(&name) {
                table.push(name);
            }
        }
    }
    let mut listed: Vec<String> = KEY_VERIFIERS.iter().map(|name| name.to_string()).collect();
    assert_eq!(listed.len(), KEY_VERIFIERS.len());
    table.sort();
    listed.sort();
    listed.dedup();
    assert_eq!(listed.len(), KEY_VERIFIERS.len(), "a name is listed twice");
    assert_eq!(listed, table);

    // What checks sums of BLS keys is not a verifier of account keys, and
    // the name nothing holds code under is gone.
    for not_one in [account!("verify-bls"), account!("verify-sig")] {
        assert!(!KEY_VERIFIERS.contains(&not_one), "{not_one}");
    }
}
