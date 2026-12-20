//! `cargo run`: writes `core/fixtures/vault-fixture.json`.
//! `../../build.sh fixtures` runs it, and then the relay's `make_fixture`,
//! which wraps these blocks in its TEST beacon chain.
//!
//! `cargo run -- runtime-keccak`: prints the keccak-256 of the `runtime` in
//! `offchain/contracts/EthVault.json`, which is what
//! `offchain/contracts/runtime.keccak` must hold (README.md, "The Ethereum
//! test evidence").
use ethbridge_fixtures::vault;

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {
            let path = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../core/fixtures/vault-fixture.json"
            );
            std::fs::write(path, vault::json()).unwrap();
            println!("wrote apps/eth-bridge/core/fixtures/vault-fixture.json");
        }
        Some("runtime-keccak") => println!(
            "{}",
            hex::encode(revm::primitives::keccak256(vault::runtime_code()))
        ),
        Some(other) => {
            eprintln!("unknown argument '{other}': none, or runtime-keccak");
            std::process::exit(2);
        }
    }
}
