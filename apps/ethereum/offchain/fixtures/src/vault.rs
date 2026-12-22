//! The vault on the test chain, and `core/fixtures/vault-fixture.json`.
//!
//! The checked-in contract (`offchain/contracts/EthVault.json`) is deployed
//! for the three signers the tests' providers have, with the two TEST coins
//! of `offchain/contracts` (TestCoin: 18 decimals, as the standard says a
//! coin; TetherLike: 6 decimals, answers nothing) and a TEST receiver that
//! refuses ETH. Three blocks, as the relay's TEST beacon chain has them:
//!
//! - block 1: the vault is created (its `Configured` event, its account),
//!   the coins and the receiver are created, and each coin is registered;
//! - block 2: alicesmith's deposits: 1,000,000 units of ETH (0.01 ETH),
//!   then 5 TestCoin and 250 TetherLike;
//! - block 3: three batches are executed. Batch 0 is one payment of ETH,
//!   batch 1 pays ETH and both coins, and batch 2 has a payment the vault
//!   KEEPS (ETH to the receiver that refuses it) beside one it delivers.
//!
//! Each fact of the fixture is the EVM's or the contract's own, so that the
//! Rust the tests check is not checked against itself: a digest is what the
//! vault's `digest` answers, a payments' hash is in the vault's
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
/// The TEST coins and the TEST contracts that misbehave on purpose.
pub const TEST_COIN: &str = include_str!("../../contracts/TestCoin.json");
pub const TETHER_LIKE: &str = include_str!("../../contracts/TetherLike.json");
pub const HOSTILE_COIN: &str = include_str!("../../contracts/TestHostileCoin.json");
pub const HOSTILE_RECEIVER: &str = include_str!("../../contracts/TestHostileReceiver.json");

/// The Ethereum chain the tests' bridge is set up for.
pub const CHAIN_ID: u64 = 1337;
/// The clock of the relay's TEST beacon chain (`apps/eth-relay`,
/// `core/examples/make_fixture.rs`): a slot is 12 seconds from this time.
pub const BEACON_GENESIS: u64 = 1_700_000_000;
/// The slots at which that beacon chain says each block is final.
pub const SLOTS: [u64; 3] = [9000, 9010, 9020];
/// One unit of ETH: 10 gwei.
pub const UNIT: u64 = 10 * GWEI;
/// The account the deposits are for, and its units of ETH.
pub const DEPOSITOR: &str = "alicesmith";
pub const DEPOSIT: u64 = 1_000_000;
/// Its deposits of the two coins, in units: 5 TestCoin (8 places), 250
/// TetherLike (6 places).
pub const DEPOSIT_COIN: u64 = 500_000_000;
pub const DEPOSIT_TETHER: u64 = 250_000_000;
/// The payment of batch 0: its units, and the address it is to.
pub const PAYMENT: u64 = 800_000;
pub const RECIPIENT: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";
/// The second address batch 1 pays.
pub const RECIPIENT_2: &str = "22d491bde2303f2f43325b2108d26f1eaba1e32b";
/// The number the tests' first request has in the fixture; the others
/// follow it. The vault never sees them.
pub const REQUEST: u64 = 7;
/// Who deploys the vault and pays for every transaction: the first account
/// of a development chain's well-known list (ganache's). A TEST key. With
/// it the vault has the address it always had in these tests.
const DEPLOYER: &str = "4f3edf983ac636a65a842ce7c78d9aa706d3b113bce9c46f30d7d21715b23b1d";

pub const CONFIGURED: &str = "Configured(bytes32,uint256,address,address,address)";
pub const REGISTERED: &str = "Registered(address,uint8,uint8,uint256)";
pub const DEPOSITED: &str = "Deposit(uint64,uint64,address,uint64)";
pub const EXECUTED: &str = "BatchExecuted(uint256,bytes32)";
pub const KEPT: &str = "Kept(address,address,uint256)";
pub const CLAIMED: &str = "Claimed(address,address,uint256)";
pub const EXECUTE: &str = "execute(uint256,address[],address[],uint64[],bytes[])";

/// The file. What batch 0 had before coins keeps its name (`payments`,
/// `digest`, `calldata`, `config`, `deposit`, `completed`, `account`).
#[derive(Serialize)]
pub struct Fixture {
    pub vault: String,
    pub deployment: String,
    pub chain_id: u64,
    pub signer_public_keys: Vec<String>,
    pub signer_addresses: Vec<String>,
    /// The two coins, as the vault registered them.
    pub coins: Vec<Coin>,
    /// The receiver that refuses ETH.
    pub refuser: String,
    /// Batch 0.
    pub payments: Vec<Payment>,
    pub payments_hash: String,
    pub digest: String,
    pub signatures: Vec<Signature>,
    pub calldata: String,
    /// Batch 1: ETH and both coins.
    pub mixed: Batch,
    /// Batch 2: its first payment is kept by the vault.
    pub kept: Batch,
    pub config: Proved,
    pub registered_coin: Proved,
    pub registered_tether: Proved,
    pub deposit: Proved,
    pub deposit_coin: Proved,
    pub deposit_tether: Proved,
    pub completed: Proved,
    pub completed_mixed: Proved,
    pub completed_kept: Proved,
    pub account: Witness,
}
#[derive(Serialize)]
pub struct Coin {
    pub name: String,
    pub contract: String,
    pub decimals: u8,
    pub places: u8,
    /// The coin's smallest parts in one unit, in decimal.
    pub unit: String,
}
#[derive(Serialize)]
pub struct Batch {
    pub nonce: u64,
    pub payments: Vec<Payment>,
    pub payments_hash: String,
    pub digest: String,
    pub signatures: Vec<Signature>,
    pub calldata: String,
}
#[derive(Serialize)]
pub struct Payment {
    pub request: u64,
    /// The coin's contract; forty zeros: ETH.
    pub coin: String,
    pub address: String,
    pub amount: u64,
}
#[derive(Clone, Serialize)]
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

/// `field` (`bytecode` or `runtime`) of a build record of `offchain/contracts`.
pub fn code_of(artifact: &str, field: &str) -> Vec<u8> {
    let artifact: serde_json::Value = serde_json::from_str(artifact).unwrap();
    hex::decode(artifact[field].as_str().unwrap().trim_start_matches("0x")).unwrap()
}
/// The data of the transaction that creates the contract of a build
/// record: its creation code, and its constructor's arguments.
pub fn creation(artifact: &str, arguments: &[abi::Value]) -> Vec<u8> {
    let mut code = code_of(artifact, "bytecode");
    code.extend_from_slice(&abi::tuple(arguments));
    code
}
/// The code that creates the vault, and the code that is then at its address.
pub fn creation_code() -> Vec<u8> {
    code_of(ARTIFACT, "bytecode")
}
pub fn runtime_code() -> Vec<u8> {
    code_of(ARTIFACT, "runtime")
}
/// The data of the transaction that creates a vault of `identity` for
/// three signers.
pub fn vault_creation(identity: B256, signers: [Address; 3]) -> Vec<u8> {
    creation(
        ARTIFACT,
        &[
            abi::bytes32(identity),
            abi::Value::Fixed(signers.iter().map(|s| abi::address(*s)).collect()),
        ],
    )
}

/// One payment of a batch, as the vault is given it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pay {
    /// The coin's contract; `Address::ZERO`: ETH.
    pub coin: Address,
    pub to: Address,
    pub units: u64,
}
/// The hash of a batch's payments: keccak-256 of each payment's coin (20
/// bytes), receiver (20) and units (8, big-endian), one after another.
pub fn payments_hash(payments: &[Pay]) -> B256 {
    let mut packed = vec![];
    for pay in payments {
        packed.extend_from_slice(pay.coin.as_slice());
        packed.extend_from_slice(pay.to.as_slice());
        packed.extend_from_slice(&pay.units.to_be_bytes());
    }
    keccak256(&packed)
}
/// The data of the call that executes batch `nonce`: by the general rule of
/// the ABI, not by the bridge's encoder.
pub fn execute_call(nonce: u64, payments: &[Pay], signatures: &[Vec<u8>]) -> Vec<u8> {
    abi::call(
        EXECUTE,
        &[
            abi::uint(nonce),
            abi::Value::Array(payments.iter().map(|p| abi::address(p.coin)).collect()),
            abi::Value::Array(payments.iter().map(|p| abi::address(p.to)).collect()),
            abi::Value::Array(payments.iter().map(|p| abi::uint(p.units)).collect()),
            abi::Value::Array(
                signatures
                    .iter()
                    .map(|s| abi::Value::Bytes(s.clone()))
                    .collect(),
            ),
        ],
    )
}
/// What the vault at `vault` answers as the digest of batch `nonce` with
/// these payments.
pub fn digest_of(chain: &Chain, vault: Address, nonce: u64, payments: &[Pay]) -> B256 {
    B256::from_slice(
        &chain
            .call(
                Address::ZERO,
                vault,
                U256::ZERO,
                abi::call(
                    "digest(uint256,bytes32)",
                    &[abi::uint(nonce), abi::bytes32(payments_hash(payments))],
                ),
            )
            .expect("the vault's digest"),
    )
}
/// Batch `nonce`, signed by `signing` (two signers, in any order): the
/// vault's digest, the two signatures in the order the vault asks for (by
/// signer address), and the call that executes it.
pub fn signed_batch(
    chain: &Chain,
    vault: Address,
    signing: [&Signer; 2],
    nonce: u64,
    payments: &[Pay],
) -> (B256, Vec<Signature>, Vec<u8>) {
    let digest = digest_of(chain, vault, nonce, payments);
    let mut signing = signing.to_vec();
    signing.sort_by_key(|s| s.address);
    let signatures: Vec<Signature> = signing.iter().map(|s| s.sign(digest)).collect();
    let standard: Vec<Vec<u8>> = signatures
        .iter()
        .map(|s| hex::decode(&s.standard).unwrap())
        .collect();
    (digest, signatures, execute_call(nonce, payments, &standard))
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
fn address(hex: &str) -> Address {
    Address::from_slice(&hex::decode(hex).unwrap())
}
fn at(slot: u64) -> u64 {
    BEACON_GENESIS + 12 * slot
}

/// A batch of the run: its payments with the numbers the tests' requests
/// have, and what it was executed with.
pub struct Executed {
    pub nonce: u64,
    pub requests: Vec<u64>,
    pub payments: Vec<Pay>,
    pub payments_hash: B256,
    pub digest: B256,
    /// The two signatures, in the order the vault asks for.
    pub signatures: Vec<Signature>,
    pub calldata: Vec<u8>,
}

/// The test chain after the three blocks, and what was made on the way.
pub struct Run {
    pub chain: Chain,
    pub deployer: Key,
    pub vault: Address,
    pub signers: Vec<Signer>,
    /// TestCoin and TetherLike.
    pub coin: Address,
    pub tether: Address,
    /// The receiver that refuses ETH.
    pub refuser: Address,
    /// Batches 0, 1 and 2.
    pub batches: Vec<Executed>,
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
    let me = deployer.address;
    // A contract's address is its creator's and the creator's nonce.
    let [vault, coin, tether, refuser] = [0, 1, 2, 3].map(|nonce| me.create(nonce));
    let call = |to: Address, data: Vec<u8>| Tx::call(&deployer, to, data);

    // Block 1: the vault, for the three providers' addresses; the coins
    // (their creator holds a million of each) and the receiver, which is
    // told to refuse; and the registration of each coin, by a transaction
    // of an account with no code.
    let million = |decimals: u32| U256::from(1_000_000) * U256::from(10).pow(U256::from(decimals));
    let register = |coin: Address| abi::call("register(address)", &[abi::address(coin)]);
    let block = chain.mine(
        at(SLOTS[0]),
        vec![
            Tx::create(
                &deployer,
                vault_creation(deployment(), [0, 1, 2].map(|i| signers[i].address)),
            ),
            Tx::create(&deployer, creation(TEST_COIN, &[abi::uint(million(18))])),
            Tx::create(&deployer, creation(TETHER_LIKE, &[abi::uint(million(6))])),
            Tx::create(
                &deployer,
                creation(
                    HOSTILE_RECEIVER,
                    &[abi::address(Address::ZERO), abi::Value::Bytes(vec![])],
                ),
            ),
            call(refuser, abi::call("setMode(uint8)", &[abi::uint(1u8)])),
            call(vault, register(coin)),
            call(vault, register(tether)),
        ],
    );
    for (transaction, receipt) in block.receipts.iter().enumerate() {
        assert!(
            receipt.success,
            "transaction {transaction} of block 1 failed"
        );
    }
    for (index, made) in [vault, coin, tether, refuser].into_iter().enumerate() {
        assert_eq!(block.receipts[index].created, Some(made));
    }
    // (Not assert_eq: a failure would print both codes.)
    assert!(
        chain.code(vault) == runtime_code(),
        "what the creation code leaves is not the checked-in runtime"
    );

    // Block 2: the deposits. ETH first: it is the vault's deposit 1.
    let allow = |amount: U256| {
        abi::call(
            "approve(address,uint256)",
            &[abi::address(vault), abi::uint(amount)],
        )
    };
    let deposit_token = |coin: Address, amount: U256| {
        abi::call(
            "depositToken(address,uint256,uint64)",
            &[
                abi::address(coin),
                abi::uint(amount),
                abi::uint(depositor()),
            ],
        )
    };
    // 5 TestCoin: its unit is 10^10 of its smallest parts. 250 TetherLike:
    // its unit is its smallest part.
    let coins = U256::from(DEPOSIT_COIN) * U256::from(10).pow(U256::from(10));
    let tethers = U256::from(DEPOSIT_TETHER);
    let block = chain.mine(
        at(SLOTS[1]),
        vec![
            call(
                vault,
                abi::call("deposit(uint64)", &[abi::uint(depositor())]),
            )
            .value(U256::from(DEPOSIT) * U256::from(UNIT)),
            call(coin, allow(coins)),
            call(vault, deposit_token(coin, coins)),
            call(tether, allow(tethers)),
            call(vault, deposit_token(tether, tethers)),
        ],
    );
    for (transaction, receipt) in block.receipts.iter().enumerate() {
        assert!(
            receipt.success,
            "transaction {transaction} of block 2 failed"
        );
    }

    // The batches. A payments' hash is by the rule the vault's source says;
    // a digest is the vault's own answer. The first two providers sign, as
    // in the tests.
    let (to, to_2) = (address(RECIPIENT), address(RECIPIENT_2));
    let pay = |coin: Address, to: Address, units: u64| Pay { coin, to, units };
    let planned = [
        vec![pay(Address::ZERO, to, PAYMENT)],
        vec![
            pay(Address::ZERO, to, 100_000),
            pay(coin, to, 300_000_000),
            pay(tether, to_2, 200_000_000),
        ],
        vec![
            pay(Address::ZERO, refuser, 50_000),
            pay(coin, to, 100_000_000),
        ],
    ];
    let (mut batches, mut request) = (vec![], REQUEST);
    for (nonce, payments) in planned.into_iter().enumerate() {
        let nonce = nonce as u64;
        let (digest, signatures, calldata) =
            signed_batch(&chain, vault, [&signers[0], &signers[1]], nonce, &payments);
        batches.push(Executed {
            nonce,
            requests: (request..).take(payments.len()).collect(),
            payments_hash: payments_hash(&payments),
            digest,
            signatures,
            calldata,
            payments,
        });
        request += batches[nonce as usize].payments.len() as u64;
    }

    // Block 3: anyone executes the batches, in their order.
    let block = chain.mine(
        at(SLOTS[2]),
        batches
            .iter()
            .map(|batch| call(vault, batch.calldata.clone()))
            .collect(),
    );
    for (batch, executed) in batches.iter().zip(&block.receipts) {
        assert!(executed.success, "batch {} was not executed", batch.nonce);
        // The vault hashed the payments itself, and says what it hashed.
        let event = &executed.logs[executed.log(vault, abi::topic(EXECUTED)).unwrap()];
        assert_eq!(
            event.data.data[32..64],
            batch.payments_hash[..],
            "the vault hashed the payments to something else"
        );
        // Only batch 2 has a payment the vault kept: its first.
        let kept = executed.log(vault, abi::topic(KEPT)).is_some();
        assert_eq!(kept, batch.nonce == 2, "batch {}", batch.nonce);
    }

    Run {
        chain,
        deployer,
        vault,
        signers,
        coin,
        tether,
        refuser,
        batches,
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
    let log = |block: u64, transaction: usize, event: &str| {
        evidence::log(&run.chain, block, transaction, run.vault, abi::topic(event))
    };
    let payments = |batch: &Executed| -> Vec<Payment> {
        batch
            .payments
            .iter()
            .zip(&batch.requests)
            .map(|(pay, request)| Payment {
                request: *request,
                coin: hex::encode(pay.coin),
                address: hex::encode(pay.to),
                amount: pay.units,
            })
            .collect()
    };
    let batch = |batch: &Executed| Batch {
        nonce: batch.nonce,
        payments: payments(batch),
        payments_hash: hex::encode(batch.payments_hash),
        digest: hex::encode(batch.digest),
        signatures: batch.signatures.clone(),
        calldata: hex::encode(&batch.calldata),
    };
    // A coin as the vault registered it: read from the vault, and from its
    // `Registered` event.
    let coin = |name: &str, contract: Address, registered: &Proved| {
        let ethrelay_core::Fact::Receipt(fact) = &registered.fact else {
            panic!()
        };
        let data = hex::decode(&fact.data).unwrap();
        let unit = run
            .chain
            .call(
                Address::ZERO,
                run.vault,
                U256::ZERO,
                abi::call("unitOf(address)", &[abi::address(contract)]),
            )
            .unwrap();
        assert_eq!(data[12..32], contract[..]);
        assert_eq!(data[96..128], unit[..]);
        Coin {
            name: name.into(),
            contract: hex::encode(contract),
            decimals: data[63],
            places: data[95],
            unit: U256::from_be_slice(&unit).to_string(),
        }
    };
    let registered_coin = log(1, 5, REGISTERED);
    let registered_tether = log(1, 6, REGISTERED);
    let first = &run.batches[0];
    Fixture {
        vault: hex::encode(run.vault),
        deployment: hex::encode(deployment()),
        chain_id: CHAIN_ID,
        signer_public_keys: run.signers.iter().map(|s| s.public.clone()).collect(),
        signer_addresses: run.signers.iter().map(|s| hex::encode(s.address)).collect(),
        coins: vec![
            coin("TestCoin", run.coin, &registered_coin),
            coin("TetherLike", run.tether, &registered_tether),
        ],
        refuser: hex::encode(run.refuser),
        payments: payments(first),
        payments_hash: hex::encode(first.payments_hash),
        digest: hex::encode(first.digest),
        signatures: first.signatures.clone(),
        calldata: hex::encode(&first.calldata),
        mixed: batch(&run.batches[1]),
        kept: batch(&run.batches[2]),
        config: log(1, 0, CONFIGURED),
        registered_coin,
        registered_tether,
        deposit: log(2, 0, DEPOSITED),
        deposit_coin: log(2, 2, DEPOSITED),
        deposit_tether: log(2, 4, DEPOSITED),
        completed: log(3, 0, EXECUTED),
        completed_mixed: log(3, 1, EXECUTED),
        completed_kept: log(3, 2, EXECUTED),
        account,
    }
}

/// The bytes of `core/fixtures/vault-fixture.json`.
pub fn json() -> String {
    serde_json::to_string_pretty(&fixture()).unwrap() + "\n"
}
