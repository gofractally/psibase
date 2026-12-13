//! THE KEY ROOTS OF A TEST ACCOUNT, from a seed given on the command line:
//! what `key-roots.set` publishes for it, so that a walk without a browser
//! (`packages/local/XFiles/client/tests/live.rs`, which derives the same
//! keys from the same seed) finds them on the chain. A test tool: it is
//! given a private seed in the clear and is never part of a node, a plugin
//! or a page.
//!
//!   key_roots <seed hex, 32 bytes> <chain id hex> <account>
//!
//! Prints one line of JSON: `{ "suite", "encRoot", "sigRoot" }` (hex).

use psibase_app_keys as keys;
use xfiles_wire as wire;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes32 = |text: &str, what: &str| -> [u8; 32] {
        wire::from_hex(&text.to_lowercase())
            .and_then(|bytes| bytes.try_into().ok())
            .unwrap_or_else(|| panic!("{what} is 32 bytes of hex"))
    };
    let (seed, chain_id) = (
        bytes32(&args[1], "the seed"),
        bytes32(&args[2], "the chain id"),
    );
    let account = wire::number_of(&args[3]).expect("an account's name");
    let root = |kind| {
        keys::root_private(&seed, &chain_id, account, kind)
            .unwrap()
            .public()
            .unwrap()
            .encode()
    };
    println!(
        "{{\"suite\":{},\"encRoot\":\"{}\",\"sigRoot\":\"{}\"}}",
        keys::SUITE,
        wire::hex(&root(keys::KIND_ENC)),
        wire::hex(&root(keys::KIND_SIG))
    );
}
