//! The checked-in Ethereum test evidence of the bridge is what this crate
//! makes of the checked-in vault, and the vault's code hash is its code's.
use ethbridge_fixtures::vault;
use revm::primitives::keccak256;

const CHECKED_IN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../core/fixtures/vault-fixture.json"
);

/// `core/fixtures/vault-fixture.json` is, byte for byte, what the generator
/// writes now, and two runs write the same bytes. When this fails, the
/// vault's code, the generator or the file changed without the others:
/// `./build.sh fixtures` writes the file (and the relay's) again.
///
/// Making the file runs the vault's creation code in the EVM and refuses to
/// go on unless what it leaves at the vault's address is the checked-in
/// `runtime`, and unless every proof passes the validator's own check
/// (`vault::run`, `evidence`).
#[test]
fn the_checked_in_vault_fixture_is_what_the_generator_writes() {
    let made = vault::json();
    assert!(made == vault::json(), "two runs of the generator differ");
    // Not assert_eq: a failure would print both files.
    assert!(
        made == std::fs::read_to_string(CHECKED_IN).unwrap(),
        "core/fixtures/vault-fixture.json is not what the generator writes now"
    );
}

/// `offchain/contracts/runtime.keccak`, the code hash the bridge's service
/// accepts, is the keccak-256 of the `runtime` in `EthVault.json`, and so
/// is the hash that file records for itself.
#[test]
fn runtime_keccak_is_the_keccak_256_of_the_checked_in_runtime() {
    let hash = hex::encode(keccak256(vault::runtime_code()));
    assert_eq!(vault::RUNTIME_KECCAK.trim(), hash);
    let artifact: serde_json::Value = serde_json::from_str(vault::ARTIFACT).unwrap();
    assert_eq!(artifact["runtimeKeccak"], format!("0x{hash}"));
}

/// The deposit names its owner by the number the account has today.
#[test]
fn the_deposit_is_for_the_number_alicesmith_has_today() {
    let fixture = vault::fixture();
    let ethrelay_core::Fact::Receipt(deposit) = &fixture.deposit.fact else {
        panic!()
    };
    let owner = u64::from_str_radix(&deposit.data[64 + 48..128], 16).unwrap();
    assert_eq!(owner, psibase_names::account_number_from_str("alicesmith"));
    assert_eq!(psibase_names::account_number_to_string(owner), "alicesmith");
}
