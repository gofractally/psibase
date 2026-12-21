//! The ETH vault on the test chain, and `core/fixtures/vault-fixture.json`.
//!
//! The checked-in contract (`offchain/contracts/EthVault.json`) is deployed
//! for the three signers the tests' providers have, alicesmith deposits, and the
//! batch the tests' bridge makes is executed with two providers' signatures:
//!
//! - block 1: the vault is created (its `Configured` event, and its account);
//! - block 2: `deposit` for alicesmith, 1,000,000 units (0.01 ETH);
//! - block 3: `execute` of batch 0, 800,000 units to one address.
//!
//! Each fact of the fixture is the EVM's or the contract's own, so that the
//! Rust the tests check is not checked against itself: the digest is what
//! the vault's `digest` answers, the payments' hash is in the vault's
//! `BatchExecuted` event, and the call data is encoded here by the general
//! rule ([`crate::abi`]), not by the bridge's own encoder.
use crate::{
    abi,
    chain::{Chain, Key, Tx, GWEI},
    evidence::{self, Proved},
};
use ethrelay_core::Witness;
use k256::ecdsa::{RecoveryId, VerifyingKey};
use revm::primitives::{keccak256, Address, B256, U256};
use serde::Serialize;

/// What solc made of `EthVault.sol`: `bytecode` creates it, `runtime` is
/// what is then at its address.
pub const ARTIFACT: &str = include_str!("../../contracts/EthVault.json");
/// The keccak-256 of `runtime`: the code hash the bridge's service accepts.
pub const RUNTIME_KECCAK: &str = include_str!("../../contracts/runtime.keccak");

/// The Ethereum chain the tests' bridge is set up for.
pub const CHAIN_ID: u64 = 1337;
/// The clock of the relay's TEST beacon chain (`apps/eth-relay`,
/// `core/examples/make_fixture.rs`): a slot is 12 seconds from this time.
pub const BEACON_GENESIS: u64 = 1_700_000_000;
/// The slots at which that beacon chain says each block is final.
pub const SLOTS: [u64; 3] = [9000, 9010, 9020];
/// One unit of the bridge's token: 10 gwei.
pub const UNIT: u64 = 10 * GWEI;
/// The account the deposit is for, and its units.
pub const DEPOSITOR: &str = "alicesmith";
pub const DEPOSIT: u64 = 1_000_000;
/// The payment of batch 0: its units, and the address it is to.
pub const PAYMENT: u64 = 800_000;
pub const RECIPIENT: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";
/// The number the tests' request has in the fixture. The vault never sees it.
pub const REQUEST: u64 = 7;
/// Who deploys the vault and pays for every transaction: the first account
/// of a development chain's well-known list (ganache's). A TEST key. With
/// it the vault has the address it always had in these tests.
const DEPLOYER: &str = "4f3edf983ac636a65a842ce7c78d9aa706d3b113bce9c46f30d7d21715b23b1d";

pub const CONFIGURED: &str = "Configured(bytes32,uint256,address,address,address)";
pub const DEPOSITED: &str = "Deposit(uint64,uint64,uint64)";
pub const EXECUTED: &str = "BatchExecuted(uint256,bytes32,uint64)";

/// The file, in the order it has always had.
#[derive(Serialize)]
pub struct Fixture {
    pub vault: String,
    pub deployment: String,
    pub chain_id: u64,
    pub signer_public_keys: Vec<String>,
    pub signer_addresses: Vec<String>,
    pub payments: Vec<Payment>,
    pub payments_hash: String,
    pub digest: String,
    pub signatures: Vec<Signature>,
    pub calldata: String,
    pub config: Proved,
    pub deposit: Proved,
    pub completed: Proved,
    pub account: Witness,
}
#[derive(Serialize)]
pub struct Payment {
    pub request: u64,
    pub address: String,
    pub amount: u64,
}
#[derive(Serialize)]
pub struct Signature {
    /// The signer's key, compressed.
    pub public: String,
    /// r and s: what a provider publishes.
    pub compact: String,
    /// r, s and v (27 or 28): what the vault reads.
    pub standard: String,
}

/// A provider of the tests: provider `n` (1, 2, 3) has the seed of 32
/// bytes `n`, and the bridge's key with it is the signing app's key `n`,
/// child 0/0.
pub struct Signer {
    seed: String,
    key: u32,
    pub public: String,
    pub address: Address,
}
impl Signer {
    pub fn new(n: u32) -> Self {
        let seed = format!("{n:02x}").repeat(32);
        let root = signing_core::public_key(&seed, n).unwrap();
        let public = signing_core::child_public(&root, &[0, 0]).unwrap();
        Self {
            seed,
            key: n,
            address: address_of(&verifying_key(&public)),
            public,
        }
    }
    /// The provider's signature of `digest`, as its daemon makes it, and
    /// the same with the `v` Ethereum adds.
    pub fn sign(&self, digest: B256) -> Signature {
        let compact =
            signing_core::sign(&self.seed, self.key, &[0, 0], &hex::encode(digest)).unwrap();
        let signature =
            k256::ecdsa::Signature::from_slice(&hex::decode(&compact).unwrap()).unwrap();
        let key = verifying_key(&self.public);
        let v = (0..2u8)
            .find(|v| {
                VerifyingKey::recover_from_prehash(
                    digest.as_slice(),
                    &signature,
                    RecoveryId::from_byte(*v).unwrap(),
                )
                .ok()
                    == Some(key)
            })
            .expect("a signature of this key");
        Signature {
            public: self.public.clone(),
            standard: format!("{compact}{:02x}", 27 + v),
            compact,
        }
    }
}
fn verifying_key(public: &str) -> VerifyingKey {
    VerifyingKey::from_sec1_bytes(&hex::decode(public).unwrap()).unwrap()
}
fn address_of(key: &VerifyingKey) -> Address {
    Address::from_slice(&keccak256(&key.to_encoded_point(false).as_bytes()[1..])[12..])
}

fn artifact(field: &str) -> Vec<u8> {
    let artifact: serde_json::Value = serde_json::from_str(ARTIFACT).unwrap();
    hex::decode(artifact[field].as_str().unwrap().trim_start_matches("0x")).unwrap()
}
/// The code that creates the vault, and the code that is then at its address.
pub fn creation_code() -> Vec<u8> {
    artifact("bytecode")
}
pub fn runtime_code() -> Vec<u8> {
    artifact("runtime")
}

/// The identity the tests' vault is deployed with.
pub fn deployment() -> B256 {
    keccak256("psibase ETH bridge public fixture")
}
/// The number the bridge reads as the depositor: the account's number, by
/// the tree's own code.
pub fn depositor() -> u64 {
    let number = psibase_names::account_number_from_str(DEPOSITOR);
    assert_ne!(number, 0, "an account name");
    number
}
fn recipient() -> Address {
    Address::from_slice(&hex::decode(RECIPIENT).unwrap())
}
fn at(slot: u64) -> u64 {
    BEACON_GENESIS + 12 * slot
}

/// The test chain after the three blocks, and what was made on the way.
pub struct Run {
    pub chain: Chain,
    pub deployer: Key,
    pub vault: Address,
    pub signers: Vec<Signer>,
    pub digest: B256,
    pub payments_hash: B256,
    /// The two signatures the batch was executed with, in the order the
    /// vault asks for (by signer address).
    pub signatures: Vec<Signature>,
    pub calldata: Vec<u8>,
}

pub fn run() -> Run {
    let deployer = Key::new(DEPLOYER);
    let signers: Vec<Signer> = (1..=3).map(Signer::new).collect();
    let thousand_eth = U256::from(1000) * U256::from(10).pow(U256::from(18));
    let mut chain = Chain::new(
        CHAIN_ID,
        BEACON_GENESIS,
        &[(deployer.address, thousand_eth)],
    );

    // Block 1: the vault, for the three providers' addresses.
    let mut code = creation_code();
    code.extend_from_slice(&abi::tuple(&[
        abi::bytes32(deployment()),
        abi::Value::Fixed(signers.iter().map(|s| abi::address(s.address)).collect()),
    ]));
    let created = &chain
        .mine(at(SLOTS[0]), vec![Tx::create(&deployer, code)])
        .receipts[0];
    assert!(created.success, "the vault was not created");
    let vault = created.created.unwrap();
    // (Not assert_eq: a failure would print both codes.)
    assert!(
        chain.code(vault) == runtime_code(),
        "what the creation code leaves is not the checked-in runtime"
    );

    // Block 2: the deposit.
    let deposit = abi::call("deposit(uint64)", &[abi::uint(depositor())]);
    let value = U256::from(DEPOSIT) * U256::from(UNIT);
    let deposited = &chain
        .mine(
            at(SLOTS[1]),
            vec![Tx::call(&deployer, vault, deposit).value(value)],
        )
        .receipts[0];
    assert!(deposited.success, "the deposit failed");

    // The batch: one payment. Its hash is keccak-256 of each payment's
    // address and amount, packed; its digest is the vault's own answer.
    let mut packed = recipient().to_vec();
    packed.extend_from_slice(&PAYMENT.to_be_bytes());
    let payments_hash = keccak256(&packed);
    let digest = B256::from_slice(
        &chain
            .call(
                deployer.address,
                vault,
                U256::ZERO,
                abi::call(
                    "digest(uint256,bytes32)",
                    &[abi::uint(0u64), abi::bytes32(payments_hash)],
                ),
            )
            .expect("the vault's digest"),
    );
    // The first two providers sign, as in the tests.
    let mut signing: Vec<&Signer> = signers.iter().take(2).collect();
    signing.sort_by_key(|s| s.address);
    let signatures: Vec<Signature> = signing.iter().map(|s| s.sign(digest)).collect();

    // Block 3: anyone executes the batch.
    let calldata = abi::call(
        "execute(uint256,address[],uint64[],bytes[])",
        &[
            abi::uint(0u64),
            abi::Value::Array(vec![abi::address(recipient())]),
            abi::Value::Array(vec![abi::uint(PAYMENT)]),
            abi::Value::Array(
                signatures
                    .iter()
                    .map(|s| abi::Value::Bytes(hex::decode(&s.standard).unwrap()))
                    .collect(),
            ),
        ],
    );
    let executed = &chain
        .mine(
            at(SLOTS[2]),
            vec![Tx::call(&deployer, vault, calldata.clone())],
        )
        .receipts[0];
    assert!(executed.success, "the batch was not executed");
    // The vault hashed the payments itself, and says what it hashed.
    let event = &executed.logs[executed.log(vault, abi::topic(EXECUTED)).unwrap()];
    assert_eq!(
        event.data.data[32..64],
        payments_hash[..],
        "the vault hashed the payments to something else"
    );

    Run {
        chain,
        deployer,
        vault,
        signers,
        digest,
        payments_hash,
        signatures,
        calldata,
    }
}

pub fn fixture() -> Fixture {
    let run = run();
    let (account, account_fact) = evidence::account(&run.chain, 1, run.vault);
    // What the bridge's `init` asks of the vault's account.
    assert_eq!(account_fact.code_hash, RUNTIME_KECCAK.trim());
    assert_eq!(
        account_fact.code_hash,
        hex::encode(keccak256(runtime_code()))
    );
    Fixture {
        vault: hex::encode(run.vault),
        deployment: hex::encode(deployment()),
        chain_id: CHAIN_ID,
        signer_public_keys: run.signers.iter().map(|s| s.public.clone()).collect(),
        signer_addresses: run.signers.iter().map(|s| hex::encode(s.address)).collect(),
        payments: vec![Payment {
            request: REQUEST,
            address: RECIPIENT.into(),
            amount: PAYMENT,
        }],
        payments_hash: hex::encode(run.payments_hash),
        digest: hex::encode(run.digest),
        signatures: run.signatures,
        calldata: hex::encode(&run.calldata),
        config: evidence::log(&run.chain, 1, 0, run.vault, abi::topic(CONFIGURED)),
        deposit: evidence::log(&run.chain, 2, 0, run.vault, abi::topic(DEPOSITED)),
        completed: evidence::log(&run.chain, 3, 0, run.vault, abi::topic(EXECUTED)),
        account,
    }
}

/// The bytes of `core/fixtures/vault-fixture.json`.
pub fn json() -> String {
    serde_json::to_string_pretty(&fixture()).unwrap() + "\n"
}
