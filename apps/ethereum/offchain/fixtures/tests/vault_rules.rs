//! The vault's own rules, each asked of the checked-in code in the EVM:
//! registering a coin, deposits, batches, what a batch keeps, what a coin's
//! contract or a receiver can do to a batch (nothing), gas, signatures, and
//! that nothing leaves but to a payment's signed receiver.
//!
//! The coins and receivers that misbehave are the TEST contracts of
//! `offchain/contracts` (TestHostileCoin, TestHostileReceiver).
use ethbridge_fixtures::{
    abi,
    chain::{Chain, Key, Receipt, Tx},
    vault::{self, Pay, Signer},
};
use revm::{
    context_interface::result::ExecutionResult,
    primitives::{keccak256, Address, B256, U256},
};

const ETH: Address = Address::ZERO;
/// Ethereum's limit of one transaction's gas (EIP-7825).
const TRANSACTION_GAS_LIMIT: u64 = 16_777_216;
/// THE BOUND these tests hold `execute` to: with this much gas a batch of
/// `payments` payments goes through whatever its coins and receivers do.
const BATCH_BOUND: u64 = 150_000;
const PAYMENT_BOUND: u64 = 240_000;
fn bound(payments: usize) -> u64 {
    BATCH_BOUND + PAYMENT_BOUND * payments as u64
}

/// TestHostileCoin's modes.
mod coin {
    pub const HONEST: u8 = 0;
    pub const REVERTS: u8 = 1;
    pub const BURNS: u8 = 2;
    pub const FALSE: u8 = 3;
    pub const TWO: u8 = 4;
    pub const SHORT: u8 = 5;
    pub const BOMB: u8 = 6;
    pub const SMALL: u8 = 7;
    pub const REENTERS: u8 = 8;
    pub const NOTHING: u8 = 9;
    pub const FEE: u8 = 10;
    pub const TAKES: u8 = 11;
    pub const SHRINKS: u8 = 12;
}
/// TestHostileReceiver's modes.
mod receiver {
    pub const ACCEPTS: u8 = 0;
    pub const REFUSES: u8 = 1;
    pub const BURNS: u8 = 2;
    pub const REENTERS: u8 = 3;
    pub const HEAVY: u8 = 4;
}

fn ten(n: u32) -> U256 {
    U256::from(10).pow(U256::from(n))
}
fn units(n: u64) -> U256 {
    U256::from(n) * U256::from(vault::UNIT)
}
fn word(n: impl TryInto<U256>) -> Vec<u8> {
    n.try_into()
        .ok()
        .expect("a number")
        .to_be_bytes::<32>()
        .to_vec()
}
/// An address nothing is at.
fn plain(n: u8) -> Address {
    Address::repeat_byte(n)
}
/// The data of a `require` that failed with `text`.
fn error(text: &str) -> Vec<u8> {
    abi::call(
        "Error(string)",
        &[abi::Value::Bytes(text.as_bytes().to_vec())],
    )
}
/// Why a call failed: the text of its `require`, `panic 0x..` for a failed
/// check of the compiler's (0x11: arithmetic), or nothing (out of gas, or a
/// failure without words).
fn reason(revert: &[u8]) -> String {
    if revert.len() >= 68 && revert[..4] == abi::selector("Error(string)") {
        let len = U256::from_be_slice(&revert[36..68]).to::<usize>();
        String::from_utf8(revert[68..68 + len].to_vec()).unwrap()
    } else if revert.len() == 36 && revert[..4] == abi::selector("Panic(uint256)") {
        format!("panic 0x{:02x}", revert[35])
    } else {
        assert!(revert.is_empty(), "{}", hex::encode(revert));
        String::new()
    }
}
fn register(coin: Address) -> Vec<u8> {
    abi::call("register(address)", &[abi::address(coin)])
}
fn deposit(to: u64) -> Vec<u8> {
    abi::call("deposit(uint64)", &[abi::uint(to)])
}
fn deposit_token(coin: Address, amount: U256, to: u64) -> Vec<u8> {
    abi::call(
        "depositToken(address,uint256,uint64)",
        &[abi::address(coin), abi::uint(amount), abi::uint(to)],
    )
}
fn claim(coin: Address, to: Address) -> Vec<u8> {
    abi::call(
        "claimFor(address,address)",
        &[abi::address(coin), abi::address(to)],
    )
}
fn pay(coin: Address, to: Address, units: u64) -> Pay {
    Pay { coin, to, units }
}

/// What a call would do with `gas`, and no more.
#[derive(Debug, PartialEq)]
enum Tried {
    /// It went through: how many payments the vault kept, and the gas used.
    Done { kept: usize, used: u64 },
    /// It failed as a whole, with these words (none: out of gas).
    Failed(String),
}

/// A test chain with the vault on it, and one account with no code that
/// pays for everything and holds every coin it creates.
struct World {
    chain: Chain,
    payer: Key,
    vault: Address,
    /// The three providers, in their own order (1, 2, 3).
    signers: Vec<Signer>,
}
impl World {
    fn new() -> Self {
        let payer = Key::new(&"11".repeat(32));
        let signers: Vec<Signer> = (1..=3).map(Signer::new).collect();
        let mut chain = Chain::new(vault::CHAIN_ID, 1_000, &[(payer.address, ten(24))]);
        let code =
            vault::vault_creation(vault::deployment(), [0, 1, 2].map(|i| signers[i].address));
        let created = chain.mine(1_012, vec![Tx::create(&payer, code)]).receipts[0].clone();
        assert!(created.success);
        Self {
            chain,
            payer,
            vault: created.created.unwrap(),
            signers,
        }
    }
    /// One transaction of the payer, in a block of its own.
    fn send(&mut self, to: Address, value: U256, data: Vec<u8>, gas: u64) -> Receipt {
        let time = self.chain.head().timestamp + 12;
        let tx = Tx {
            from: &self.payer,
            to: Some(to),
            value,
            data,
            gas,
        };
        self.chain.mine(time, vec![tx]).receipts[0].clone()
    }
    /// A transaction that must go through.
    fn ok(&mut self, to: Address, data: Vec<u8>) -> Receipt {
        let receipt = self.send(to, U256::ZERO, data, 3_000_000);
        assert!(receipt.success, "{:?}", reason(&receipt.output));
        receipt
    }
    fn create(&mut self, artifact: &str, arguments: &[abi::Value]) -> Address {
        let time = self.chain.head().timestamp + 12;
        let code = vault::creation(artifact, arguments);
        let receipt = self
            .chain
            .mine(time, vec![Tx::create(&self.payer, code)])
            .receipts[0]
            .clone();
        assert!(receipt.success, "{:?}", reason(&receipt.output));
        receipt.created.unwrap()
    }
    /// What a call by the payer answers now; nothing is kept.
    fn ask(&self, to: Address, value: U256, data: Vec<u8>) -> Result<Vec<u8>, Vec<u8>> {
        self.chain.call(self.payer.address, to, value, data)
    }
    /// The words a call by the payer is refused with.
    fn refused(&self, to: Address, value: U256, data: Vec<u8>) -> String {
        reason(
            &self
                .ask(to, value, data)
                .expect_err("the call went through"),
        )
    }
    fn number(&self, to: Address, signature: &str, arguments: &[abi::Value]) -> U256 {
        U256::from_be_slice(
            &self
                .ask(to, U256::ZERO, abi::call(signature, arguments))
                .unwrap(),
        )
    }
    /// What `who` holds of a coin, in its smallest parts.
    fn of(&self, coin: Address, who: Address) -> U256 {
        if coin == ETH {
            self.chain.balance(who)
        } else {
            self.number(coin, "balanceOf(address)", &[abi::address(who)])
        }
    }
    fn outstanding(&self, coin: Address) -> U256 {
        self.number(self.vault, "outstanding(address)", &[abi::address(coin)])
    }
    fn claimable(&self, coin: Address, who: Address) -> U256 {
        self.number(
            self.vault,
            "claimable(address,address)",
            &[abi::address(coin), abi::address(who)],
        )
    }
    fn unit(&self, coin: Address) -> U256 {
        self.number(self.vault, "unitOf(address)", &[abi::address(coin)])
    }
    fn next_batch(&self) -> u64 {
        self.number(self.vault, "nextBatch()", &[]).to::<u64>()
    }
    /// A TestHostileCoin: the payer holds its supply.
    fn hostile_coin(&mut self, supply: U256, decimals: u8, says: bool) -> Address {
        self.create(
            vault::HOSTILE_COIN,
            &[
                abi::uint(supply),
                abi::uint(decimals),
                abi::uint(says as u8),
            ],
        )
    }
    /// A TestHostileReceiver in `mode`.
    fn receiver(&mut self, mode: u8) -> Address {
        let made = self.create(
            vault::HOSTILE_RECEIVER,
            &[abi::address(ETH), abi::Value::Bytes(vec![])],
        );
        self.mode(made, mode);
        made
    }
    fn mode(&mut self, contract: Address, mode: u8) {
        self.ok(contract, abi::call("setMode(uint8)", &[abi::uint(mode)]));
    }
    /// What a hostile contract in its REENTERS mode calls.
    fn reentry(&mut self, contract: Address, target: Address, data: Vec<u8>) {
        self.ok(
            contract,
            abi::call(
                "setReentry(address,bytes)",
                &[abi::address(target), abi::Value::Bytes(data)],
            ),
        );
    }
    fn allow(&mut self, coin: Address, amount: U256) {
        self.ok(
            coin,
            abi::call(
                "approve(address,uint256)",
                &[abi::address(self.vault), abi::uint(amount)],
            ),
        );
    }
    /// A deposit that must go through: of ETH, or of a coin (allowed first).
    fn deposit(&mut self, coin: Address, amount: U256, to: u64) -> Receipt {
        let receipt = if coin == ETH {
            self.send(self.vault, amount, deposit(to), 1_000_000)
        } else {
            self.allow(coin, amount);
            self.send(
                self.vault,
                U256::ZERO,
                deposit_token(coin, amount, to),
                1_000_000,
            )
        };
        assert!(receipt.success, "{:?}", reason(&receipt.output));
        receipt
    }
    /// A coin of the checked-in TEST coins (a million of it), registered.
    fn test_coin(&mut self, artifact: &str, decimals: u32) -> Address {
        let made = self.create(artifact, &[abi::uint(ten(6 + decimals))]);
        self.ok(self.vault, register(made));
        made
    }
    /// The call that executes batch `nonce` with `payments`, signed by the
    /// first two providers.
    fn signed(&self, nonce: u64, payments: &[Pay]) -> Vec<u8> {
        let signing = [&self.signers[0], &self.signers[1]];
        vault::signed_batch(&self.chain, self.vault, signing, nonce, payments).2
    }
    /// Executes the next batch, with `gas`.
    fn execute(&mut self, payments: &[Pay], gas: u64) -> Receipt {
        let data = self.signed(self.next_batch(), payments);
        self.send(self.vault, U256::ZERO, data, gas)
    }
    /// What a call of the vault would do with `gas` and no more.
    fn with_gas(&self, data: &[u8], gas: u64) -> Tried {
        let from = self.payer.address;
        match self
            .chain
            .simulate_with(from, Some(self.vault), U256::ZERO, data.to_vec(), gas)
        {
            Ok(result) => {
                let used = result.tx_gas_used();
                match result {
                    ExecutionResult::Success { logs, .. } => Tried::Done {
                        kept: logs
                            .iter()
                            .filter(|log| log.topics()[0] == abi::topic(vault::KEPT))
                            .count(),
                        used,
                    },
                    ExecutionResult::Revert { output, .. } => Tried::Failed(reason(&output)),
                    ExecutionResult::Halt { .. } => Tried::Failed(String::new()),
                }
            }
            // Less than a transaction costs before it runs.
            Err(_) => Tried::Failed(String::new()),
        }
    }
    /// The least gas with which a call of the vault goes through.
    fn least_gas(&self, data: &[u8]) -> u64 {
        let works = |gas: u64| matches!(self.with_gas(data, gas), Tried::Done { .. });
        let (mut fails, mut goes) = (0, 30_000_000);
        assert!(works(goes));
        while goes - fails > 1 {
            let middle = (fails + goes) / 2;
            if works(middle) {
                goes = middle;
            } else {
                fails = middle;
            }
        }
        goes
    }
}

/// The payments the vault said it kept: coin, receiver, amount.
fn kept(vault: Address, receipt: &Receipt) -> Vec<(Address, Address, U256)> {
    receipt
        .logs
        .iter()
        .filter(|log| log.address == vault && log.topics()[0] == abi::topic(vault::KEPT))
        .map(|log| {
            let data = &log.data.data;
            (
                Address::from_slice(&data[12..32]),
                Address::from_slice(&data[44..64]),
                U256::from_be_slice(&data[64..96]),
            )
        })
        .collect()
}
/// The one event `emitter` wrote with `signature`: its data.
fn said(receipt: &Receipt, emitter: Address, signature: &str) -> Vec<u8> {
    let mut found = receipt
        .logs
        .iter()
        .filter(|log| log.address == emitter && log.topics()[0] == abi::topic(signature));
    let log = found.next().unwrap_or_else(|| panic!("no {signature}"));
    assert!(found.next().is_none(), "{signature} more than once");
    assert_eq!(log.topics().len(), 1);
    log.data.data.to_vec()
}

/// Section 1 of the rules: `register`.
#[test]
fn a_coin_is_registered_once_with_the_places_its_supply_leaves_room_for() {
    let mut w = World::new();
    let vault = w.vault;
    let room = U256::from(u64::MAX / 4);
    // The coin (its decimals, whether it says them, its supply), and what
    // the vault makes of it (decimals, places, unit).
    let cases = [
        // 18 decimals: 8 places.
        (18, true, ten(24), 18, 8, ten(10)),
        // 6 decimals: all 6.
        (6, true, ten(12), 6, 6, ten(0)),
        (0, true, ten(3), 0, 0, ten(0)),
        // A coin that does not answer `decimals` has none.
        (9, false, ten(15), 0, 0, ten(0)),
        // A supply that would not leave room in 64 bits forces fewer
        // places: 10^30 of 18 decimals is 10^20 units at 8 places, 10^19
        // at 7 and 10^18 at 6, and the room is some 4.6 * 10^18.
        (18, true, ten(30), 18, 6, ten(12)),
        // Exactly the room is room enough; one more is not.
        (8, true, room, 8, 8, ten(0)),
        (8, true, room + U256::from(1), 8, 7, ten(1)),
        // A supply nothing leaves room for: no places at all.
        (2, true, U256::MAX, 2, 0, ten(2)),
        // The most decimals a number of 256 bits can have.
        (77, true, ten(77), 77, 8, ten(69)),
    ];
    for (decimals, says, supply, read, places, unit) in cases {
        let made = w.hostile_coin(supply, decimals, says);
        assert_eq!(w.unit(made), U256::ZERO);
        let registered = w.ok(vault, register(made));
        assert_eq!(
            said(&registered, vault, vault::REGISTERED),
            [
                made.into_word().to_vec(),
                word(read),
                word(places),
                word(unit)
            ]
            .concat(),
            "{decimals} decimals"
        );
        assert_eq!(w.unit(made), unit);
        // Once.
        assert_eq!(w.refused(vault, U256::ZERO, register(made)), "registered");
    }
    // More decimals than a number can have.
    let odd = w.hostile_coin(ten(3), 78, true);
    assert_eq!(w.refused(vault, U256::ZERO, register(odd)), "decimals");
    // ETH, the vault itself and an address with no code are no coins.
    for no_coin in [ETH, vault, plain(0xaa), w.payer.address] {
        assert_eq!(
            w.refused(vault, U256::ZERO, register(no_coin)),
            "not a coin"
        );
    }
    // ETH is registered from the start, with its unit of 10 gwei.
    assert_eq!(w.unit(ETH), units(1));

    // Only a call straight from an account with no code: a contract that
    // calls for somebody is refused,
    let fresh = w.hostile_coin(ten(12), 6, true);
    let through = w.receiver(receiver::ACCEPTS);
    let forwarded = abi::call(
        "forward(address,bytes)",
        &[abi::address(vault), abi::Value::Bytes(register(fresh))],
    );
    assert_eq!(
        w.refused(through, U256::ZERO, forwarded),
        "direct calls only"
    );
    // and so is one that calls while it is being created (it has no code
    // yet, but it is not who sent the transaction).
    let born = w.create(
        vault::HOSTILE_RECEIVER,
        &[abi::address(vault), abi::Value::Bytes(register(fresh))],
    );
    assert_eq!(w.number(born, "created()", &[]), U256::ZERO);
    assert_eq!(
        w.ask(born, U256::ZERO, abi::call("createdAnswer()", &[]))
            .unwrap(),
        keccak256(error("direct calls only")).to_vec()
    );
    assert_eq!(w.unit(fresh), U256::ZERO);
    // The same coin, registered by a plain transaction.
    w.ok(vault, register(fresh));
    assert_eq!(w.unit(fresh), ten(0));
}

/// Section 2: deposits.
#[test]
fn a_deposit_credits_the_units_that_arrived_and_has_the_next_number() {
    let mut w = World::new();
    let vault = w.vault;
    let deposited = |receipt: &Receipt| said(receipt, vault, vault::DEPOSITED);
    let event = |id: u64, to: u64, coin: Address, units: u64| {
        [word(id), word(to), coin.into_word().to_vec(), word(units)].concat()
    };

    // ETH: whole units, for somebody. Plain ETH is not taken.
    assert_eq!(
        w.refused(vault, U256::from(1), deposit(123)),
        "deposit units"
    );
    let more = units(1) + U256::from(1);
    assert_eq!(w.refused(vault, more, deposit(123)), "deposit units");
    assert_eq!(w.refused(vault, units(1), deposit(0)), "deposit units");
    assert_eq!(w.refused(vault, U256::ZERO, deposit(123)), "deposit units");
    assert!(w.ask(vault, units(1), vec![]).is_err());
    let first = w.deposit(ETH, units(5), 123);
    assert_eq!(deposited(&first), event(1, 123, ETH, 5));
    assert_eq!(w.outstanding(ETH), U256::from(5));

    // A coin as the standard says it (18 decimals: a unit is 10^10 of its
    // parts). What is under one unit stays in the vault and is nobody's.
    let good = w.test_coin(vault::TEST_COIN, 18);
    let odd = U256::from(300_000_000u64) * ten(10) + ten(10) - U256::from(1);
    let second = w.deposit(good, odd, 124);
    assert_eq!(deposited(&second), event(2, 124, good, 300_000_000));
    assert_eq!(w.of(good, vault), odd);
    assert_eq!(w.outstanding(good), U256::from(300_000_000u64));
    // Less than one unit is no deposit.
    w.allow(good, ten(10));
    let under = ten(10) - U256::from(1);
    assert_eq!(
        w.refused(vault, U256::ZERO, deposit_token(good, under, 124)),
        "deposit units"
    );
    assert_eq!(
        w.refused(vault, U256::ZERO, deposit_token(good, ten(10), 0)),
        "deposit units"
    );

    // A coin that answers nothing (Tether's way).
    let tether = w.test_coin(vault::TETHER_LIKE, 6);
    let third = w.deposit(tether, U256::from(250_000_000u64), 125);
    assert_eq!(deposited(&third), event(3, 125, tether, 250_000_000));

    // A coin that keeps a fee on a transfer: what ARRIVED is credited.
    let hostile = w.hostile_coin(ten(12), 6, true);
    w.ok(vault, register(hostile));
    w.mode(hostile, coin::FEE);
    let fourth = w.deposit(hostile, U256::from(1_000_000u64), 126);
    assert_eq!(deposited(&fourth), event(4, 126, hostile, 990_000));
    assert_eq!(w.of(hostile, vault), U256::from(990_000u64));
    assert_eq!(w.outstanding(hostile), U256::from(990_000u64));

    // A coin whose `transferFrom` calls the vault again (`execute` of a
    // batch rightly signed, which pays a thief the ETH deposited): the
    // way in is shut while a deposit runs, and the deposit is credited.
    let thief = plain(0xee);
    let stolen = w.signed(0, &[pay(ETH, thief, 5)]);
    assert!(w.ask(vault, U256::ZERO, stolen.clone()).is_ok());
    w.mode(hostile, coin::REENTERS);
    w.reentry(hostile, vault, stolen);
    let reentered = w.deposit(hostile, U256::from(1_000u64), 126);
    assert_eq!(
        said(&reentered, hostile, "Reentered(bool,bytes32)"),
        [word(0), keccak256(error("reentrant")).to_vec()].concat()
    );
    assert_eq!(deposited(&reentered), event(5, 126, hostile, 1_000));
    assert_eq!((w.of(ETH, thief), w.next_batch()), (U256::ZERO, 0));

    // A coin that takes and gives nothing, or does nothing and says it
    // did, credits nothing and is refused; so is one that says no, one
    // that fails, and one that leaves the vault with less than it had.
    let amount = U256::from(1_000u64);
    w.allow(hostile, amount);
    for (mode, words) in [
        (coin::TAKES, "deposit units"),
        (coin::NOTHING, "deposit units"),
        (coin::FALSE, "coin refused"),
        (coin::REVERTS, "coin refused"),
        (coin::TWO, "coin refused"),
        (coin::SHRINKS, "coin took funds"),
    ] {
        w.mode(hostile, mode);
        assert_eq!(
            w.refused(vault, U256::ZERO, deposit_token(hostile, amount, 126)),
            words,
            "mode {mode}"
        );
    }
    // A coin nobody registered, and ETH by the coins' way.
    let unknown = w.hostile_coin(ten(12), 6, true);
    w.allow(unknown, amount);
    for which in [unknown, ETH, plain(0xaa)] {
        assert_eq!(
            w.refused(vault, U256::ZERO, deposit_token(which, amount, 126)),
            "not registered"
        );
    }

    // What is deposited of a coin and not yet paid never passes 64 bits.
    let huge = w.hostile_coin(U256::from(1) << 70, 0, true);
    w.ok(vault, register(huge));
    assert_eq!(w.unit(huge), ten(0));
    let all = U256::from(u64::MAX);
    w.allow(huge, all + U256::from(1));
    assert_eq!(
        w.refused(
            vault,
            U256::ZERO,
            deposit_token(huge, all + U256::from(1), 127)
        ),
        "deposit units"
    );
    let fifth = w.deposit(huge, all, 127);
    assert_eq!(deposited(&fifth), event(6, 127, huge, u64::MAX));
    assert_eq!(w.outstanding(huge), all);
    w.allow(huge, U256::from(1));
    assert_eq!(
        w.refused(vault, U256::ZERO, deposit_token(huge, U256::from(1), 127)),
        "deposit units"
    );
    // Each deposit had the next number, whatever its coin, and a refused
    // one had none.
    assert_eq!(w.number(vault, "nextDeposit()", &[]), U256::from(7));
}

/// Section 3: a batch pays at once, and keeps what it cannot deliver.
#[test]
fn a_batch_pays_every_payment_at_once_and_keeps_what_it_cannot_deliver() {
    let mut w = World::new();
    let vault = w.vault;
    let good = w.test_coin(vault::TEST_COIN, 18);
    let tether = w.test_coin(vault::TETHER_LIKE, 6);
    w.deposit(ETH, units(1_000_000), 123);
    w.deposit(good, U256::from(500_000_000u64) * ten(10), 123);
    w.deposit(tether, U256::from(250_000_000u64), 123);
    let refuser = w.receiver(receiver::REFUSES);
    let (a, b) = (plain(0xa1), plain(0xb2));
    let payments = [
        pay(ETH, a, 800_000),
        pay(good, a, 300_000_000),
        pay(ETH, refuser, 50_000),
        pay(tether, b, 200_000_000),
    ];
    let executed = w.execute(&payments, bound(payments.len()));
    assert!(executed.success, "{:?}", reason(&executed.output));
    assert_eq!(
        said(&executed, vault, vault::EXECUTED),
        [word(0), vault::payments_hash(&payments).to_vec()].concat()
    );
    // Every payment that could be delivered was, in this transaction.
    assert_eq!(w.of(ETH, a), units(800_000));
    assert_eq!(w.of(good, a), U256::from(300_000_000u64) * ten(10));
    assert_eq!(w.of(tether, b), U256::from(200_000_000u64));
    // The one that could not is kept for its receiver, and said.
    assert_eq!(kept(vault, &executed), [(ETH, refuser, units(50_000))]);
    assert_eq!(w.claimable(ETH, refuser), units(50_000));
    assert_eq!(w.of(ETH, refuser), U256::ZERO);
    assert_eq!(w.of(ETH, vault), units(200_000));
    // Every payment left what is outstanding of its coin, kept or not.
    assert_eq!(w.outstanding(ETH), U256::from(150_000));
    assert_eq!(w.outstanding(good), U256::from(200_000_000u64));
    assert_eq!(w.outstanding(tether), U256::from(50_000_000u64));
    // The same batch a second time is no batch.
    let again = w.signed(0, &payments);
    assert_eq!(w.refused(vault, U256::ZERO, again), "batch shape");

    // While it cannot be delivered, a claim fails and it stays kept.
    assert_eq!(
        w.refused(vault, U256::ZERO, claim(ETH, refuser)),
        "recipient rejected ETH"
    );
    let failed = w.send(vault, U256::ZERO, claim(ETH, refuser), 1_000_000);
    assert!(!failed.success);
    assert_eq!(w.claimable(ETH, refuser), units(50_000));
    // Nothing is kept for anybody else, or of another coin.
    assert_eq!(w.refused(vault, U256::ZERO, claim(ETH, a)), "nothing kept");
    assert_eq!(
        w.refused(vault, U256::ZERO, claim(good, refuser)),
        "nothing kept"
    );

    // When it can be: anyone claims, and the receiver is who is paid.
    w.mode(refuser, receiver::ACCEPTS);
    let before = w.of(ETH, w.payer.address);
    let claimed = w.ok(vault, claim(ETH, refuser));
    assert_eq!(
        said(&claimed, vault, vault::CLAIMED),
        [
            ETH.into_word().to_vec(),
            refuser.into_word().to_vec(),
            word(units(50_000))
        ]
        .concat()
    );
    assert_eq!(w.of(ETH, refuser), units(50_000));
    assert!(
        w.of(ETH, w.payer.address) < before,
        "who claimed paid the gas"
    );
    assert_eq!(w.claimable(ETH, refuser), U256::ZERO);
    assert_eq!(w.of(ETH, vault), units(150_000));
    assert_eq!(
        w.refused(vault, U256::ZERO, claim(ETH, refuser)),
        "nothing kept"
    );

    // A receiver that calls the vault again while its claim pays it
    // (`execute` of the next batch, rightly signed, which pays it more):
    // the way in is shut while a claim runs, and the claim pays once.
    w.mode(refuser, receiver::REFUSES);
    let executed = w.execute(&[pay(ETH, refuser, 10_000)], bound(1));
    assert_eq!(kept(vault, &executed), [(ETH, refuser, units(10_000))]);
    let more = w.signed(2, &[pay(ETH, refuser, 100_000)]);
    assert!(w.ask(vault, U256::ZERO, more.clone()).is_ok());
    w.mode(refuser, receiver::REENTERS);
    w.reentry(refuser, vault, more);
    let claimed = w.ok(vault, claim(ETH, refuser));
    assert_eq!(
        said(&claimed, refuser, "Reentered(bool,bytes32)"),
        [word(0), keccak256(error("reentrant")).to_vec()].concat()
    );
    assert_eq!(w.of(ETH, refuser), units(60_000));
    assert_eq!(
        (w.next_batch(), w.outstanding(ETH)),
        (2, U256::from(140_000))
    );
}

/// What the hostile payment of a batch came to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Delivered,
    Kept,
}

/// The world of section 4: ETH, a good coin and a hostile one are
/// deposited, and each batch is three payments, the hostile one between
/// two good ones.
struct Hostile {
    w: World,
    good: Address,
    hostile: Address,
    /// Who the good payments are to.
    a: Address,
    b: Address,
}
impl Hostile {
    fn new() -> Self {
        let mut w = World::new();
        let good = w.test_coin(vault::TEST_COIN, 18);
        let hostile = w.hostile_coin(ten(15), 6, true);
        w.ok(w.vault, register(hostile));
        w.deposit(ETH, units(10_000_000), 123);
        w.deposit(good, U256::from(1_000_000_000u64) * ten(10), 123);
        w.deposit(hostile, U256::from(1_000_000_000u64), 123);
        Self {
            w,
            good,
            hostile,
            a: plain(0xa1),
            b: plain(0xb2),
        }
    }
    /// Executes the next batch: 1,000 units of ETH to `a`, the payment
    /// `between`, and 2,000 units of the good coin to `b`, WITH THE BOUND'S
    /// GAS. The batch goes through, both good payments arrive, the vault
    /// holds less of each good coin by exactly what was paid of it, and
    /// `between` is delivered or kept as `fate` says.
    fn batch(&mut self, what: &str, between: Pay, fate: Fate) -> Receipt {
        let (w, a, b, good) = (&mut self.w, self.a, self.b, self.good);
        let vault = w.vault;
        let payments = [pay(ETH, a, 1_000), between, pay(good, b, 2_000)];
        let held = |w: &World| {
            [
                w.of(ETH, a),
                w.of(good, b),
                w.of(ETH, vault),
                w.of(good, vault),
            ]
        };
        let outstanding = |w: &World| [ETH, good, between.coin].map(|coin| w.outstanding(coin));
        let (before, owed, nonce) = (held(w), outstanding(w), w.next_batch());
        let claimable = w.claimable(between.coin, between.to);
        let value = U256::from(between.units) * w.unit(between.coin);

        let executed = w.execute(&payments, bound(3));
        assert!(executed.success, "{what}: {:?}", reason(&executed.output));
        assert!(executed.gas_used <= bound(3), "{what}");
        assert_eq!(w.next_batch(), nonce + 1, "{what}");
        assert_eq!(
            said(&executed, vault, vault::EXECUTED),
            [word(nonce), vault::payments_hash(&payments).to_vec()].concat(),
            "{what}"
        );
        // The good payments arrived, whatever the one between them did.
        let after = held(w);
        assert_eq!(after[0], before[0] + units(1_000), "{what}: ETH");
        assert_eq!(
            after[1],
            before[1] + U256::from(2_000) * ten(10),
            "{what}: coin"
        );
        // The vault holds less of the good coin by that payment and no
        // more, and less ETH by what was sent (a kept payment of ETH stays).
        let eth_sent = match (between.coin == ETH, fate) {
            (true, Fate::Delivered) => units(1_000) + value,
            _ => units(1_000),
        };
        assert_eq!(after[2], before[2] - eth_sent, "{what}: the vault's ETH");
        assert_eq!(
            after[3],
            before[3] - U256::from(2_000) * ten(10),
            "{what}: the vault's coin"
        );
        // What is outstanding of each coin is less by its payments.
        let now = outstanding(w);
        let paid = |coin: Address| {
            U256::from(
                payments
                    .iter()
                    .filter(|p| p.coin == coin)
                    .map(|p| p.units)
                    .sum::<u64>(),
            )
        };
        for (index, coin) in [ETH, good, between.coin].into_iter().enumerate() {
            assert_eq!(now[index], owed[index] - paid(coin), "{what}: outstanding");
        }
        match fate {
            Fate::Delivered => {
                assert!(kept(vault, &executed).is_empty(), "{what}");
                assert_eq!(w.claimable(between.coin, between.to), claimable, "{what}");
            }
            Fate::Kept => {
                assert_eq!(
                    kept(vault, &executed),
                    [(between.coin, between.to, value)],
                    "{what}"
                );
                assert_eq!(
                    w.claimable(between.coin, between.to),
                    claimable + value,
                    "{what}"
                );
            }
        }
        executed
    }
    /// What the hostile contract said its call from inside a payment came
    /// to: whether it worked, and the keccak of what was answered.
    fn reentered(&self, executed: &Receipt, contract: Address) -> (bool, B256) {
        let data = said(executed, contract, "Reentered(bool,bytes32)");
        (data[31] == 1, B256::from_slice(&data[32..64]))
    }
}

/// Section 4: nothing a coin's contract or a receiver does makes `execute`
/// fail or cost more than its bound.
#[test]
fn nothing_a_coin_or_a_receiver_does_stops_a_batch_or_costs_more_than_its_bound() {
    let mut h = Hostile::new();
    let (vault, hostile) = (h.w.vault, h.hostile);
    let mut to = 0x10u8;
    // A new plain address for each hostile payment.
    let mut next = || {
        to += 1;
        plain(to)
    };

    // A receiver that fails, and one that uses all the gas it is given.
    let refuser = h.w.receiver(receiver::REFUSES);
    h.batch("receiver reverts", pay(ETH, refuser, 500), Fate::Kept);
    let burner = h.w.receiver(receiver::BURNS);
    let burned = h.batch("receiver burns its gas", pay(ETH, burner, 500), Fate::Kept);
    assert!(
        burned.gas_used > 150_000,
        "the receiver had its whole allowance"
    );

    // A coin whose `transfer` fails, burns its gas, says no, answers a
    // number that is not one, answers too little, or answers a megabyte.
    for (what, mode, fate) in [
        ("coin reverts", coin::REVERTS, Fate::Kept),
        ("coin burns its gas", coin::BURNS, Fate::Kept),
        ("coin answers false", coin::FALSE, Fate::Kept),
        ("coin answers 2", coin::TWO, Fate::Kept),
        ("coin answers 31 bytes", coin::SHORT, Fate::Kept),
        // A megabyte cannot be answered within the allowance: the send
        // runs out of it.
        ("coin answers a megabyte", coin::BOMB, Fate::Kept),
        // 64 KiB can, and the vault reads one word of it: a one.
        ("coin answers 64 KiB", coin::SMALL, Fate::Delivered),
        // Moves nothing and says it did: delivered, as far as the vault
        // can know. (`batch` holds that the vault's ETH and good coin are
        // what the good payments left.)
        (
            "coin moves nothing and answers true",
            coin::NOTHING,
            Fate::Delivered,
        ),
        ("coin keeps a fee", coin::FEE, Fate::Delivered),
        ("an honest coin", coin::HONEST, Fate::Delivered),
    ] {
        h.w.mode(hostile, mode);
        let receiver = next();
        let executed = h.batch(what, pay(hostile, receiver, 700), fate);
        let got = h.w.of(hostile, receiver);
        match mode {
            coin::BURNS | coin::BOMB => assert!(executed.gas_used > 150_000, "{what}"),
            coin::NOTHING => assert_eq!(got, U256::ZERO),
            coin::FEE => assert_eq!(got, U256::from(693)),
            coin::HONEST | coin::SMALL => assert_eq!(got, U256::from(700)),
            _ => {}
        }
    }

    // A coin whose `transfer` calls the vault again: each way in is shut
    // while a batch runs, and the payment is delivered all the same.
    h.w.mode(hostile, coin::REENTERS);
    let shut = (false, keccak256(error("reentrant")));
    let thief = plain(0xee);
    let unregistered = h.w.hostile_coin(ten(12), 6, true);
    // `execute` of the NEXT batch, rightly signed (it pays the thief): it
    // would go through if the vault let it in.
    let stolen =
        h.w.signed(h.w.next_batch() + 1, &[pay(ETH, thief, 5_000_000)]);
    let ways = [
        ("execute", stolen.clone()),
        // What batch 0 kept for the receiver that refused, now that it
        // would take it.
        ("claimFor", claim(ETH, refuser)),
        ("deposit", deposit(123)),
        ("depositToken", deposit_token(hostile, U256::from(1), 123)),
        ("register", register(unregistered)),
    ];
    h.w.mode(refuser, receiver::ACCEPTS);
    for (way, data) in ways {
        h.w.reentry(hostile, vault, data);
        let receiver = next();
        let what = format!("coin re-enters {way}");
        let executed = h.batch(&what, pay(hostile, receiver, 700), Fate::Delivered);
        assert_eq!(h.reentered(&executed, hostile), shut, "{what}");
        assert_eq!(h.w.of(hostile, receiver), U256::from(700), "{what}");
    }
    assert_eq!(h.w.of(ETH, thief), U256::ZERO);
    assert_eq!(h.w.claimable(ETH, refuser), units(500));
    assert_eq!(h.w.unit(unregistered), U256::ZERO);
    // A receiver of ETH that calls the vault again while it is paid.
    let reenterer = h.w.receiver(receiver::REENTERS);
    let stolen =
        h.w.signed(h.w.next_batch() + 1, &[pay(ETH, thief, 5_000_000)]);
    h.w.reentry(reenterer, vault, stolen);
    let executed = h.batch(
        "receiver re-enters execute",
        pay(ETH, reenterer, 500),
        Fate::Delivered,
    );
    assert_eq!(h.reentered(&executed, reenterer), shut);
    assert_eq!(h.w.of(ETH, reenterer), units(500));
    assert_eq!(h.w.of(ETH, thief), U256::ZERO);
    // (The claim the coin could not make from inside is there to make.)
    h.w.ok(vault, claim(ETH, refuser));
    assert_eq!(h.w.of(ETH, refuser), units(500));

    // A coin that answers nothing (Tether's way): delivered.
    let tether = h.w.test_coin(vault::TETHER_LIKE, 6);
    h.w.deposit(tether, U256::from(1_000_000u64), 123);
    let receiver = next();
    h.batch(
        "a coin that answers nothing",
        pay(tether, receiver, 900),
        Fate::Delivered,
    );
    assert_eq!(h.w.of(tether, receiver), U256::from(900));

    // A coin that blocks the receiver: kept; a claim fails while it is
    // blocked and delivers after.
    h.w.mode(hostile, coin::HONEST);
    let blocked = next();
    let block = |on: bool| {
        abi::call(
            "setBlocked(address,bool)",
            &[abi::address(blocked), abi::uint(on as u8)],
        )
    };
    h.w.ok(hostile, block(true));
    h.batch(
        "coin blocks the receiver",
        pay(hostile, blocked, 700),
        Fate::Kept,
    );
    assert_eq!(
        h.w.refused(vault, U256::ZERO, claim(hostile, blocked)),
        "coin refused"
    );
    let failed =
        h.w.send(vault, U256::ZERO, claim(hostile, blocked), 1_000_000);
    assert!(!failed.success);
    assert_eq!(h.w.claimable(hostile, blocked), U256::from(700));
    assert_eq!(h.w.of(hostile, blocked), U256::ZERO);
    h.w.ok(hostile, block(false));
    let claimed = h.w.ok(vault, claim(hostile, blocked));
    assert_eq!(
        said(&claimed, vault, vault::CLAIMED),
        [
            hostile.into_word().to_vec(),
            blocked.into_word().to_vec(),
            word(700)
        ]
        .concat()
    );
    assert_eq!(h.w.of(hostile, blocked), U256::from(700));
    assert_eq!(h.w.claimable(hostile, blocked), U256::ZERO);
    assert_eq!(
        h.w.refused(vault, U256::ZERO, claim(hostile, blocked)),
        "nothing kept"
    );
    // A claim of a coin that says no fails, and what was kept stays kept.
    h.w.mode(hostile, coin::FALSE);
    let unpaid = next();
    h.batch("coin answers false", pay(hostile, unpaid, 700), Fate::Kept);
    assert_eq!(
        h.w.refused(vault, U256::ZERO, claim(hostile, unpaid)),
        "coin refused"
    );

    // After all of it the vault holds, of ETH and of the good coin, what
    // is outstanding and what it keeps for the receiver that burns.
    let eth = h.w.outstanding(ETH) * units(1) + h.w.claimable(ETH, burner);
    assert_eq!(h.w.of(ETH, vault), eth);
    assert_eq!(h.w.of(h.good, vault), h.w.outstanding(h.good) * ten(10));
}

/// Section 5: never more units of a coin than were deposited of it.
#[test]
fn a_batch_never_pays_more_of_a_coin_than_was_deposited_of_it() {
    let mut w = World::new();
    let vault = w.vault;
    let small = w.test_coin(vault::TETHER_LIKE, 6);
    let other = w.test_coin(vault::TEST_COIN, 18);
    w.deposit(ETH, units(1_000_000), 123);
    w.deposit(small, U256::from(100), 123);
    w.deposit(other, U256::from(1_000_000) * ten(10), 123);
    // The vault holds more of the coin than was deposited (a plain
    // transfer to it): that is nobody's, and no batch pays it out.
    w.ok(
        small,
        abi::call(
            "transfer(address,uint256)",
            &[abi::address(vault), abi::uint(5_000u64)],
        ),
    );
    assert_eq!(w.of(small, vault), U256::from(5_100));
    let (a, b) = (plain(0xa1), plain(0xb2));
    // 101 units of a coin 100 were deposited of, in two payments, with
    // plenty of every other coin: refused whole, by arithmetic.
    let too_much = [pay(small, a, 60), pay(ETH, b, 10), pay(small, b, 41)];
    assert_eq!(
        w.refused(vault, U256::ZERO, w.signed(0, &too_much)),
        "panic 0x11"
    );
    let failed = w.execute(&too_much, bound(3));
    assert!(!failed.success);
    assert_eq!(reason(&failed.output), "panic 0x11");
    assert_eq!(w.next_batch(), 0);
    assert_eq!(w.of(small, a), U256::ZERO);
    assert_eq!(w.of(ETH, b), U256::ZERO);
    assert_eq!(w.outstanding(small), U256::from(100));
    assert_eq!(w.outstanding(ETH), U256::from(1_000_000));
    // More ETH than was deposited, likewise.
    let too_much = [pay(ETH, a, 1_000_000), pay(ETH, b, 1)];
    assert_eq!(
        w.refused(vault, U256::ZERO, w.signed(0, &too_much)),
        "panic 0x11"
    );
    // Exactly what was deposited goes through, and then there is none.
    let all = [pay(small, a, 60), pay(ETH, b, 10), pay(small, b, 40)];
    let executed = w.execute(&all, bound(3));
    assert!(executed.success, "{:?}", reason(&executed.output));
    assert_eq!(w.outstanding(small), U256::ZERO);
    assert_eq!(
        (w.of(small, a), w.of(small, b)),
        (U256::from(60), U256::from(40))
    );
    assert_eq!(
        w.refused(vault, U256::ZERO, w.signed(1, &[pay(small, a, 1)])),
        "panic 0x11"
    );
    // A coin nobody registered is in no batch.
    let unknown = w.hostile_coin(ten(12), 6, true);
    assert_eq!(
        w.refused(vault, U256::ZERO, w.signed(1, &[pay(unknown, a, 1)])),
        "not registered"
    );
}

/// Section 6, first half: who executes cannot make a payment fail by
/// bringing too little gas. With less than a batch needs the call fails as
/// a whole; with what it needs every good payment is delivered.
#[test]
fn too_little_gas_fails_the_whole_batch_and_never_one_payment() {
    let mut w = World::new();
    let vault = w.vault;
    let good = w.test_coin(vault::TEST_COIN, 18);
    w.deposit(ETH, units(1_000_000), 123);
    w.deposit(good, U256::from(1_000_000) * ten(10), 123);
    // A receiver that needs nearly all the gas a payment is given: the one
    // a payment would fail for if it were given less.
    let heavy = w.receiver(receiver::HEAVY);
    let (a, b) = (plain(0xa1), plain(0xb2));
    let payments = [
        pay(ETH, a, 1_000),
        pay(good, b, 2_000),
        pay(ETH, heavy, 3_000),
    ];
    let data = w.signed(0, &payments);
    let least = w.least_gas(&data);
    // With one gas less the vault itself refuses, in its words.
    assert_eq!(w.with_gas(&data, least - 1), Tried::Failed("gas".into()));
    // At every amount of gas tried, the batch fails as a whole or delivers
    // every payment: none is kept for want of gas.
    let mut tried = vec![21_000, 60_000, 100_000, 200_000, 300_000, 400_000];
    tried.extend(least - 300..least + 300);
    tried.extend((least..least + 400_000).step_by(997));
    tried.extend([bound(3), 3_000_000, 30_000_000]);
    for gas in tried {
        match w.with_gas(&data, gas) {
            Tried::Failed(_) => assert!(gas < least, "{gas}"),
            Tried::Done { kept, used } => {
                assert!(gas >= least, "{gas}");
                assert_eq!(kept, 0, "a payment was kept with {gas} gas");
                assert!(used <= gas);
            }
        }
    }
    assert!(least <= bound(3), "{least}");
    // In a block: one gas short, nothing happened; with the least, all of it.
    let failed = w.send(vault, U256::ZERO, data.clone(), least - 1);
    assert!(!failed.success);
    assert_eq!(reason(&failed.output), "gas");
    assert_eq!(w.next_batch(), 0);
    assert_eq!(
        (w.of(ETH, a), w.of(good, b), w.of(ETH, heavy)),
        (U256::ZERO, U256::ZERO, U256::ZERO)
    );
    let executed = w.send(vault, U256::ZERO, data, least);
    assert!(executed.success);
    assert!(kept(vault, &executed).is_empty());
    assert_eq!(
        (w.of(ETH, a), w.of(good, b), w.of(ETH, heavy)),
        (units(1_000), U256::from(2_000) * ten(10), units(3_000))
    );
}

/// Section 6, second half: the most a batch can cost. A batch of 32
/// payments that are ALL hostile (each uses its whole allowance of gas and
/// is kept) goes through with far less than a transaction may bring.
#[test]
fn a_batch_of_32_hostile_payments_fits_a_transaction_with_room_to_spare() {
    let mut w = World::new();
    let vault = w.vault;
    w.deposit(ETH, units(1_000_000), 123);
    // 32 receivers that burn their gas, and 32 coins that do.
    let burners: Vec<Address> = (0..32).map(|_| w.receiver(receiver::BURNS)).collect();
    let coins: Vec<Address> = (0..32)
        .map(|_| {
            let made = w.hostile_coin(ten(12), 6, true);
            w.ok(vault, register(made));
            w.deposit(made, U256::from(1_000_000), 123);
            w.mode(made, coin::BURNS);
            made
        })
        .collect();
    let batches = [
        // ETH to 32 receivers.
        (0..32)
            .map(|i| pay(ETH, burners[i], 100))
            .collect::<Vec<Pay>>(),
        // 32 coins, each to another address.
        (0..32)
            .map(|i| pay(coins[i], plain(i as u8 + 1), 100))
            .collect(),
        // One coin, to 32 addresses.
        (0..32)
            .map(|i| pay(coins[0], plain(i as u8 + 1), 100))
            .collect(),
        // ETH and coins in turn.
        (0..32)
            .map(|i| match i % 2 {
                0 => pay(ETH, burners[i], 100),
                _ => pay(coins[i], plain(i as u8 + 1), 100),
            })
            .collect(),
    ];
    let mut figures = vec![];
    for payments in &batches {
        let data = w.signed(0, payments);
        let least = w.least_gas(&data);
        assert_eq!(w.with_gas(&data, least - 1), Tried::Failed("gas".into()));
        // Every payment was kept, and each cost its whole allowance.
        let Tried::Done { kept, used } = w.with_gas(&data, least) else {
            panic!()
        };
        assert_eq!(kept, 32);
        assert!(used > 32 * 150_000, "{used}");
        // The bound of these tests holds it, and a transaction's limit
        // holds it twice over.
        assert!(least <= bound(32), "{least}");
        assert!(least * 2 < TRANSACTION_GAS_LIMIT, "{least}");
        figures.push(least);
    }
    // The figures themselves (the README and the report say them): the
    // least gas each of the four batches goes through with.
    assert_eq!(figures, [6_272_422, 6_218_347, 5_932_653, 6_253_217]);
    assert!(bound(32) * 2 < TRANSACTION_GAS_LIMIT);
    // And in a block, with the least: the batch is executed, and all 32
    // are there to claim.
    let executed = w.send(vault, U256::ZERO, w.signed(0, &batches[3]), figures[3]);
    assert!(executed.success);
    assert_eq!(kept(vault, &executed).len(), 32);
    assert_eq!(w.claimable(ETH, burners[0]), units(100));
    assert_eq!(w.claimable(coins[1], plain(2)), U256::from(100));
}

/// The EIP-712 digest of a batch, by hand: a second implementation, of
/// which neither the vault nor the bridge's `core` has a line.
fn digest_by_hand(version: &str, vault: Address, nonce: u64, payments_hash: B256) -> B256 {
    let domain_type = keccak256(
        "EIP712Domain(string name,string version,uint256 chainId,address verifyingContract,bytes32 salt)",
    );
    let domain = keccak256(
        [
            domain_type.to_vec(),
            keccak256("PsibaseETHBridge").to_vec(),
            keccak256(version).to_vec(),
            word(vault::CHAIN_ID),
            vault.into_word().to_vec(),
            vault::deployment().to_vec(),
        ]
        .concat(),
    );
    let batch = keccak256(
        [
            keccak256("Batch(uint256 nonce,bytes32 paymentsHash)").to_vec(),
            word(nonce),
            payments_hash.to_vec(),
        ]
        .concat(),
    );
    keccak256([vec![0x19, 0x01], domain.to_vec(), batch.to_vec()].concat())
}

/// Section 7: signatures, the digest of version "2", and a batch's shape.
#[test]
fn a_batch_is_signed_by_two_of_the_three_in_order_for_this_version() {
    let mut w = World::new();
    let vault = w.vault;
    let good = w.test_coin(vault::TEST_COIN, 18);
    w.deposit(ETH, units(1_000_000), 123);
    w.deposit(good, U256::from(1_000_000) * ten(10), 123);
    let (a, b) = (plain(0xa1), plain(0xb2));
    let payments = [pay(ETH, a, 1_000), pay(good, b, 2_000)];
    let hash = vault::payments_hash(&payments);
    // The payments' hash: coin, receiver and units of each, 48 bytes.
    let packed = [
        [0u8; 20].to_vec(),
        a.to_vec(),
        1_000u64.to_be_bytes().to_vec(),
        good.to_vec(),
        b.to_vec(),
        2_000u64.to_be_bytes().to_vec(),
    ]
    .concat();
    assert_eq!(packed.len(), 96);
    assert_eq!(hash, keccak256(&packed));
    // The digest the vault answers is the EIP-712 digest of version "2".
    let digest = vault::digest_of(&w.chain, vault, 0, &payments);
    assert_eq!(digest, digest_by_hand("2", vault, 0, hash));

    let mut signers: Vec<&Signer> = w.signers.iter().collect();
    signers.sort_by_key(|s| s.address);
    let sign = |signer: &Signer, digest: B256| hex::decode(signer.sign(digest).standard).unwrap();
    let execute = |payments: &[Pay], signatures: &[&Vec<u8>]| {
        let signatures: Vec<Vec<u8>> = signatures.iter().map(|s| s.to_vec()).collect();
        vault::execute_call(0, payments, &signatures)
    };
    let ask = |data: Vec<u8>| w.ask(vault, U256::ZERO, data);
    let refused = |data: Vec<u8>| w.refused(vault, U256::ZERO, data);
    let [s0, s1, s2] = [0, 1, 2].map(|i| sign(signers[i], digest));
    // Any two of the three, in the order of their addresses.
    for pair in [[&s0, &s1], [&s0, &s2], [&s1, &s2]] {
        assert!(ask(execute(&payments, &pair)).is_ok());
    }
    let authority = "signature authority";
    // One signer twice; the two in the other order.
    assert_eq!(refused(execute(&payments, &[&s0, &s0])), authority);
    assert_eq!(refused(execute(&payments, &[&s1, &s0])), authority);
    // Other payments than were signed: an amount, a receiver, a coin.
    for other in [
        [pay(ETH, a, 1_001), pay(good, b, 2_000)],
        [pay(ETH, b, 1_000), pay(good, b, 2_000)],
        [pay(good, a, 1_000), pay(good, b, 2_000)],
        [pay(good, b, 2_000), pay(ETH, a, 1_000)],
    ] {
        assert_eq!(refused(execute(&other, &[&s0, &s1])), authority);
    }
    // A signer and a stranger, in the order of their addresses.
    let stranger = Signer::new(4);
    let other = sign(&stranger, digest);
    let pair = if stranger.address > signers[0].address {
        [&s0, &other]
    } else {
        [&other, &s0]
    };
    assert_eq!(refused(execute(&payments, &pair)), authority);
    // A signature that is not 65 bytes.
    let short = s0[..64].to_vec();
    assert_eq!(
        refused(execute(&payments, &[&short, &s1])),
        "signature size"
    );
    let long = [s0.clone(), vec![0]].concat();
    assert_eq!(refused(execute(&payments, &[&long, &s1])), "signature size");
    // The same signature with its `s` in the upper half (the other point):
    // it recovers the same signer, and is refused.
    let order = U256::from_be_slice(
        &hex::decode("fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141").unwrap(),
    );
    let mut high = s0.clone();
    let s = order - U256::from_be_slice(&s0[32..64]);
    high[32..64].copy_from_slice(&s.to_be_bytes::<32>());
    high[64] = 27 + 28 - s0[64];
    assert_eq!(
        refused(execute(&payments, &[&high, &s1])),
        "signature canonicality"
    );
    // A `v` of 0 or 1 where 27 or 28 is asked.
    let mut plain_v = s0.clone();
    plain_v[64] -= 27;
    assert_eq!(
        refused(execute(&payments, &[&plain_v, &s1])),
        "signature canonicality"
    );

    // A batch signed for version "1" of the domain (the vault before
    // coins) is not signed for this vault.
    let old = digest_by_hand("1", vault, 0, hash);
    assert_ne!(old, digest);
    let [o0, o1] = [0, 1].map(|i| sign(signers[i], old));
    assert_eq!(refused(execute(&payments, &[&o0, &o1])), authority);
    // Nor is one signed for another vault, or another batch number.
    for other in [
        digest_by_hand("2", plain(0x77), 0, hash),
        digest_by_hand("2", vault, 1, hash),
    ] {
        let [o0, o1] = [0, 1].map(|i| sign(signers[i], other));
        assert_eq!(refused(execute(&payments, &[&o0, &o1])), authority);
    }

    // A batch's shape: its own number, 1 to 32 payments, as many coins as
    // receivers as amounts, two signatures.
    let shape = "batch shape";
    let call = |nonce: u64, coins: usize, receivers: usize, amounts: usize, signatures: usize| {
        abi::call(
            vault::EXECUTE,
            &[
                abi::uint(nonce),
                abi::Value::Array((0..coins).map(|_| abi::address(ETH)).collect()),
                abi::Value::Array((0..receivers).map(|_| abi::address(a)).collect()),
                abi::Value::Array((0..amounts).map(|_| abi::uint(1u64)).collect()),
                abi::Value::Array(
                    (0..signatures)
                        .map(|_| abi::Value::Bytes(s0.clone()))
                        .collect(),
                ),
            ],
        )
    };
    for (nonce, coins, receivers, amounts, signatures) in [
        (1, 1, 1, 1, 2),
        (0, 0, 0, 0, 2),
        (0, 33, 33, 33, 2),
        (0, 2, 1, 1, 2),
        (0, 1, 2, 1, 2),
        (0, 1, 1, 2, 2),
        (0, 1, 1, 1, 1),
        (0, 1, 1, 1, 3),
    ] {
        assert_eq!(
            refused(call(nonce, coins, receivers, amounts, signatures)),
            shape,
            "{nonce} {coins} {receivers} {amounts} {signatures}"
        );
    }
    // (The shape is right, and then the signatures are asked.)
    assert_eq!(refused(call(0, 32, 32, 32, 2)), authority);
    // No payment to nobody, to the vault itself, or of nothing: such a
    // batch is refused even rightly signed.
    for bad in [
        pay(ETH, ETH, 1),
        pay(ETH, vault, 1),
        pay(good, vault, 1),
        pay(ETH, a, 0),
    ] {
        assert_eq!(refused(w.signed(0, &[bad])), "payment");
    }
}

/// The operations of a contract's code: its bytes, less what a PUSH carries.
fn operations(code: &[u8]) -> Vec<u8> {
    let (mut at, mut found) = (0, vec![]);
    while at < code.len() {
        let operation = code[at];
        found.push(operation);
        at += 1;
        if (0x60..=0x7f).contains(&operation) {
            at += usize::from(operation - 0x5f);
        }
    }
    found
}

/// Section 8: nothing leaves the vault but to a payment's signed receiver.
/// There is no owner, no sweep and no upgrade: the contract has no call
/// but the ones these tests hold, takes no plain ETH and no unknown call,
/// and its code can neither run other code as itself nor remove itself.
#[test]
fn nothing_leaves_the_vault_but_to_a_payments_signed_receiver() {
    let artifact: serde_json::Value = serde_json::from_str(vault::ARTIFACT).unwrap();
    let mut functions = vec![];
    for entry in artifact["abi"].as_array().unwrap() {
        let kind = entry["type"].as_str().unwrap();
        assert!(
            ["function", "event", "constructor"].contains(&kind),
            "the vault has a {kind}"
        );
        if kind == "function" {
            let changes = !["view", "pure"].contains(&entry["stateMutability"].as_str().unwrap());
            functions.push((entry["name"].as_str().unwrap().to_string(), changes));
        }
    }
    functions.sort();
    let expected = [
        // What changes anything: a payment's own two ways out (`execute`,
        // and `claimFor` for what it kept), and the three ways in.
        ("claimFor", true),
        ("claimable", false),
        ("deployment", false),
        ("deposit", true),
        ("depositToken", true),
        ("digest", false),
        ("execute", true),
        ("nextBatch", false),
        ("nextDeposit", false),
        ("outstanding", false),
        ("register", true),
        ("signers", false),
        ("unitOf", false),
    ]
    .map(|(name, changes)| (name.to_string(), changes));
    assert_eq!(functions, expected);

    // The code at the vault's address: no DELEGATECALL (0xf4), CALLCODE
    // (0xf2), SELFDESTRUCT (0xff), CREATE (0xf0) or CREATE2 (0xf5).
    let found = operations(&vault::runtime_code());
    for forbidden in [0xf0, 0xf2, 0xf4, 0xf5, 0xff] {
        assert!(!found.contains(&forbidden), "operation {forbidden:#x}");
    }
    // (The reading is not blind: the code does call, and does not only push.)
    assert!(found.contains(&0xf1) && found.contains(&0xfa));

    let mut w = World::new();
    let vault = w.vault;
    w.deposit(ETH, units(1_000), 123);
    // Plain ETH, and a call the vault does not have, are refused.
    assert!(w.ask(vault, units(1), vec![]).is_err());
    assert!(w.ask(vault, U256::ZERO, vec![]).is_err());
    for unknown in [
        "sweep(address)",
        "owner()",
        "upgradeTo(address)",
        "withdraw(uint256)",
    ] {
        assert!(w
            .ask(
                vault,
                U256::ZERO,
                abi::call(unknown, &[abi::address(plain(1))])
            )
            .is_err());
    }
    // The signers are the three it was created for, for good.
    for (index, signer) in w.signers.iter().enumerate() {
        assert_eq!(
            w.ask(
                vault,
                U256::ZERO,
                abi::call("signers(uint256)", &[abi::uint(index as u64)])
            )
            .unwrap(),
            signer.address.into_word().to_vec()
        );
    }
    assert!(w
        .ask(
            vault,
            U256::ZERO,
            abi::call("signers(uint256)", &[abi::uint(3u64)])
        )
        .is_err());
}
