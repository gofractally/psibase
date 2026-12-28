//! DISK RESERVATIONS (gofractally/psibase#2445): the movements of the design
//! book's `services/virtual-server.md`, "Disk reservations and surge
//! pricing", each as a test with its arithmetic spelled out.
//!
//! The test service `t-storage` (the package TestStorage) writes and
//! removes rows of sizes the tests name. A row with a stored key of 20
//! bytes and a value of `v` is billed what the node counts it as
//! (`psibase::storage_cost(20, v)`, gofractally/psibase#2509): `156 + v`
//! from 159 bytes of value up, less below (a row of no value is 33).
//!
//! Every expectation is computed from the rows as they were read at the
//! start of the transaction's block, with the service's own arithmetic
//! (`Curve`, `basis_share`, `give_back_split`: tested on their own in
//! `curve_math.rs`), and compared to the unit.

use super::helpers::{
    accept, assert_error, billing_events, buy_fuel, credit_of, enable_billing, initial_setup,
    push_actions, ISSUER,
};
use crate::tables::capacity_limit_pricing::Curve;
use crate::tables::disk::{
    account_surge, basis_share, give_back_split, in_use_share, network_surge,
};
use crate::tables::tables::{
    CapacityPricing, CapacityPricingTable, DiskAccountRow, DiskAccountTable, DiskPool, DiskSurge,
    IndexPoint, IndexPointsTable,
};
use crate::Wrapper;
use psibase::services::token_types::{Quantity, TID};
use psibase::services::virtual_server::{Billed, DiskAccount, DiskIndex, DiskParams, SURGE_FLOOR};
use psibase::{
    account, status_key, tester::PRODUCER_ACCOUNT, AccountNumber, Action, Chain, Push, RunMode,
    ServiceWrapper, StatusRow, Table, TransactionTrace,
};

type Storage = t_storage::Wrapper;
pub(super) const ALICE: AccountNumber = account!("alice");
pub(super) const BOB: AccountNumber = account!("bob");

/// Billed bytes of a row of the test service with a value of `value` bytes.
pub(super) fn row(value: u32) -> u64 {
    psibase::storage_cost(20, value as u64)
}

pub(super) fn put(who: AccountNumber, id: u8, value: u32) -> Action {
    Storage::pack_from(who).put(id, 20, value)
}
pub(super) fn remove(who: AccountNumber, id: u8) -> Action {
    Storage::pack_from(who).remove(id, 20)
}
pub(super) fn buy(who: AccountNumber, bytes: u64) -> Action {
    Wrapper::pack_from(who).buy_disk(bytes)
}
pub(super) fn sell(who: AccountNumber, bytes: u64) -> Action {
    Wrapper::pack_from(who).sell_disk(bytes)
}

pub(super) fn pricing(chain: &Chain) -> CapacityPricing {
    chain
        .open::<_, CapacityPricingTable>()
        .get_index_pk()
        .get(&2u8)
        .expect("disk pricing")
}
/// THE SURGE FIGURES AS THE ROW KEEPS THEM: those of the last block that
/// had a billed transaction (gofractally/psibase#3478). Nobody reports a
/// block's start to the service, so in a block that has had none yet the
/// row is of an earlier block: its `block` says which. What the figures
/// are in the block being built is asked of the service (`surge_now`,
/// `get_disk_index`), which answers as the blocks passed leave them.
pub(super) fn surge(chain: &Chain) -> DiskSurge {
    pricing(chain).surge
}
/// The number of the block being built: the node's status row.
pub(super) fn block_being_built(chain: &Chain) -> u32 {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .expect("the status row")
        .current
        .blockNum
}
/// THE SURGE OF THE BLOCK BEING BUILT, as anybody is told it
/// (`diskState`): the multiplier, and the block the figures are of. A
/// query is answered from the rows of the last block made, in a block of
/// its own with the number and the time of the block being built.
pub(super) fn surge_now(chain: &Chain) -> (u64, u32) {
    let reply: serde_json::Value = chain
        .graphql(Wrapper::SERVICE, "query { diskState { surgePpm block } }")
        .unwrap();
    assert!(reply["errors"].is_null(), "{}", reply["errors"]);
    let state = &reply["data"]["diskState"];
    let num = |value: &serde_json::Value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or_else(|| panic!("not a number: {value}"))
    };
    (
        num(&state["surgePpm"]) + SURGE_FLOOR,
        num(&state["block"]) as u32,
    )
}
/// The points of the index's running sum, as their row keeps them.
pub(super) fn index_points(chain: &Chain) -> Vec<IndexPoint> {
    chain
        .open::<_, IndexPointsTable>()
        .get_index_pk()
        .get(&())
        .expect("the index's points")
        .points
}
pub(super) fn pool(chain: &Chain) -> DiskPool {
    pricing(chain).pool
}
/// (P, E, R) of an account: bytes paid for, bytes accrued from the pool
/// (brought up to date), bytes reserved.
pub(super) fn per(chain: &Chain, account: AccountNumber) -> (u64, u64, u64) {
    let row = disk_of(chain, account);
    (row.paid, row.accrued_at(&pool(chain)), row.reserved)
}
/// A transaction of `who` that stores nothing: its start redeems what
/// the pool has accrued to it.
pub(super) fn transacts(chain: &Chain, who: AccountNumber) -> Ran {
    run(chain, vec![Wrapper::pack_from(who).conf_buffer(None)])
}
/// The account's disk: its row without its fuel and its choice of events
/// (which are in the same row and are not the disk's).
pub(super) fn disk_of(chain: &Chain, account: AccountNumber) -> DiskAccountRow {
    let row = chain
        .open::<_, DiskAccountTable>()
        .get_index_pk()
        .get(&account)
        .unwrap_or(DiskAccountRow {
            account,
            ..Default::default()
        });
    DiskAccountRow {
        fuel: 0,
        events: 0,
        ..row
    }
}
pub(super) fn curve(p: &CapacityPricing) -> Curve {
    p.curve()
}
fn token_of(chain: &Chain) -> TID {
    use crate::tables::tables::BillingConfigTable;
    chain
        .open::<_, BillingConfigTable>()
        .get_index_pk()
        .get(&())
        .expect("billing")
        .token
}
fn fees_owed(chain: &Chain) -> u64 {
    use crate::tables::tables::FeesOwedTable;
    (&chain.open::<_, FeesOwedTable>().get_index_pk())
        .into_iter()
        .map(|row| row.amount)
        .sum()
}

/// Billing on; `who` each with fuel and one transaction behind them (their
/// credit rows exist: no escrow is taken in what follows).
pub(super) fn setup_with(chain: &Chain, who: &[AccountNumber], fuel: u64) -> TID {
    let token = initial_setup(chain).unwrap();
    for account in who {
        if *account != ALICE && *account != BOB {
            chain.new_account(*account).unwrap();
            accept(chain, token, *account);
        }
    }
    // A large row nobody pays for (billing is not on yet): see below.
    const SPARE: (u8, u32) = (250, 400_000);
    Storage::push_from(chain, ALICE)
        .put(SPARE.0, 20, SPARE.1)
        .get()
        .unwrap();
    enable_billing(chain, token).unwrap();
    // The issuer, who holds the supply, pays for everybody's fuel (and
    // first is given some of its own by the producer).
    buy_fuel(chain, token, PRODUCER_ACCOUNT, ISSUER, 1000_0000)
        .get()
        .unwrap();
    for account in who {
        buy_fuel(chain, token, ISSUER, *account, fuel)
            .get()
            .unwrap();
        Wrapper::push_from(chain, *account)
            .conf_buffer(None)
            .get()
            .unwrap();
    }
    // THE ACCOUNTS OF A TEST ARE THE ONLY ONES WITH BYTES PAID FOR. Setting
    // up made the producer and the issuer pay for rows (fuel escrows), and
    // the pool is divided among ALL accounts that have paid for bytes. So
    // each of the two frees exactly as many bytes as it has paid for, by
    // shrinking the spare row in place by that much: its bytes paid for
    // go to nothing (and become its reserved bytes), and nothing is pooled.
    let mut spare = SPARE.1;
    for account in [PRODUCER_ACCOUNT, ISSUER] {
        let paid = disk_of(chain, account).paid as u32;
        if paid > 0 {
            spare -= paid;
            let trace = push_actions(chain, vec![put(account, SPARE.0, spare)]);
            assert!(trace.error.is_none(), "{:?}", trace.error_text());
        }
        assert_eq!(disk_of(chain, account).paid, 0);
    }
    let held = pool(chain);
    assert_eq!((held.sum_paid, held.bytes), (0, 0));
    billing_events(chain);
    token
}

pub(super) fn setup(chain: &Chain) -> TID {
    setup_with(chain, &[ALICE, BOB], 20_000_0000)
}

/// The parameters with the surge fee off: no account surge, and a target
/// rate nothing reaches. For tests of the curve and the reservations
/// alone, where large amounts are taken to move the price.
pub(super) fn no_surge(chain: &Chain) {
    set_params(
        chain,
        DiskParams {
            surge_target_rate: 1 << 50,
            acct_factor_ppm: 0,
            ..DiskParams::default()
        },
    );
}

pub(super) fn set_params(chain: &Chain, params: DiskParams) {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_disk_params(params)
        .get()
        .unwrap();
    billing_events(chain);
}

/// What one transaction did, with the rows before and after it.
pub(super) struct Ran {
    pub billed: Billed,
    /// By how much the payer's credit fell (negative: it rose).
    pub paid: i64,
    pub before: (CapacityPricing, DiskAccountRow),
    pub after: (CapacityPricing, DiskAccountRow),
    /// What the transaction's settlement was told the system stored, net:
    /// the transaction's own, up to its end, and what waited from the
    /// settlement before (`super::helpers::Waiting`). Bytes nobody paid
    /// for, and what the curve moved by for them. (What this settlement
    /// stored itself is not in it: the next one is told.)
    pub system: i64,
    pub fees: u64,
    pub trace: TransactionTrace,
}

impl Ran {
    /// What disk cost the payer: the transaction's cost less its bytes
    /// and its time.
    pub fn disk(&self) -> i64 {
        self.billed.disk_cost
    }
}

/// One transaction with `actions`, paid by the sender of the first. A
/// block is started first, so that nothing moves between the reading of
/// the rows and the transaction.
pub(super) fn run(chain: &Chain, actions: Vec<Action>) -> Ran {
    let ran = try_run(chain, actions);
    assert!(ran.trace.error.is_none(), "{:?}", ran.trace.error_text());
    ran
}

pub(super) fn try_run(chain: &Chain, actions: Vec<Action>) -> Ran {
    chain.start_block();
    try_run_in_block(chain, actions)
}

/// The same, in the block being built.
pub(super) fn try_run_in_block(chain: &Chain, actions: Vec<Action>) -> Ran {
    let payer = actions[0].sender;
    let before = (pricing(chain), disk_of(chain, payer));
    // (Its credit and what waits in its fuel escrow, which is taken into
    // the credit when the credit does not cover a transaction.)
    let fuel = |chain: &Chain| {
        credit_of(chain, payer, None)
            + super::helpers::escrow_balance(
                chain,
                token_of(chain),
                psibase::services::virtual_server::fuel_address(payer, None),
            )
    };
    let (credit, fees) = (fuel(chain), fees_owed(chain));
    let trace = push_actions(chain, actions);
    let after = (pricing(chain), disk_of(chain, payer));
    let fees = fees_owed(chain) - fees;
    let paid = credit as i64 - fuel(chain) as i64;
    let (billed, system) = if trace.error.is_none() {
        let settled = trace
            .storage_settled()
            .expect("the transaction was settled");
        let system = settled.system.objectiveAdded as i64 - settled.system.objectiveRemoved as i64;
        let events = billing_events(chain);
        // (The last: events of transactions the test did not read are before it.)
        let billed = events
            .ui
            .iter()
            .rev()
            .find(|(readers, _)| readers == &vec![payer])
            .expect("the payer is told")
            .1;
        assert_eq!(billed.cost, paid, "the event says what the credit fell by");
        assert_eq!(
            billed.cost,
            (billed.net_cost + billed.cpu_cost) as i64 + billed.disk_cost
        );
        (billed, system)
    } else {
        billing_events(chain);
        (Billed::unpack(&[0u8; Billed::SIZE]).unwrap(), 0)
    };
    Ran {
        billed,
        paid,
        before,
        after,
        system,
        fees,
        trace,
    }
}

/// The bytes left after a transaction: what they were, less what the
/// payer took from the market (negative: returned), less the system's.
fn left_after(ran: &Ran, from_market: i64) -> u64 {
    (ran.before.0.remaining_capacity as i64 - from_market - ran.system) as u64
}

pub(super) fn ask<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    chain: &Chain,
    action: Action,
) -> T {
    let trace = chain.run_action(RunMode::RPC, false, action);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz::<T>(&trace.action_traces[0].raw_retval).unwrap()
}

pub(super) fn quote_cost(chain: &Chain, who: AccountNumber, bytes: u64) -> u64 {
    ask::<Quantity>(chain, Wrapper::pack_from(who).get_disk_cost(bytes)).value
}

pub(super) fn quote_give_back(chain: &Chain, who: AccountNumber, bytes: u64) -> u64 {
    ask::<Quantity>(chain, Wrapper::pack_from(who).disk_ref_quote(bytes)).value
}

/// THE BOOKS BALANCE (VS-R29): the service holds exactly the credits, the
/// curve's collateral and the fees owed; every reserved byte is some
/// account's; no account has paid for more than is stored; and every byte
/// stored is counted.
pub(super) fn sound(label: &str, chain: &Chain, token: TID) {
    assert!(
        super::credit::holds_what_it_owes(chain, token),
        "{label}: the service does not hold what it owes"
    );
    let p = pricing(chain);
    let accounts: Vec<DiskAccountRow> = (&chain.open::<_, DiskAccountTable>().get_index_pk())
        .into_iter()
        .collect();
    let reserved: u64 = accounts.iter().map(|a| a.reserved).sum();
    let paid: u64 = accounts.iter().map(|a| a.paid).sum();
    let the_pool = pool(chain);
    assert_eq!(
        reserved + the_pool.bytes,
        p.reserved,
        "{label}: reserved bytes and the pool's"
    );
    assert_eq!(
        paid, the_pool.sum_paid,
        "{label}: the sum of bytes paid for"
    );
    // THE POOL IS NEVER OVER-DIVIDED: what has accrued to the accounts
    // and what is not yet divided is no more than the pool holds. The
    // rounding is always against the accounts.
    let accrued: u64 = accounts.iter().map(|a| a.accrued_at(&the_pool)).sum();
    assert!(
        accrued <= the_pool.bytes,
        "{label}: {accrued} accrued of {} in the pool",
        the_pool.bytes
    );
    for a in &accounts {
        assert!(
            a.accrued <= a.paid,
            "{label}: {} has {} accrued and {} paid for",
            a.account,
            a.accrued,
            a.paid
        );
    }
    // Cost follows the bytes: no cost without bytes.
    for a in &accounts {
        assert!(
            a.reserved > 0 || a.cost_basis == 0,
            "{label}: {} has a basis and nothing reserved",
            a.account
        );
        assert!(
            a.paid > 0 || a.cost_in_use == 0,
            "{label}: {} has a cost in use and nothing paid for",
            a.account
        );
    }
    assert!(
        paid <= p.used(),
        "{label}: {paid} bytes paid for, {} stored",
        p.used()
    );
    assert!(
        p.remaining_capacity + p.reserved <= p.max_capacity,
        "{label}: more left and reserved than there is"
    );
    // What the curve can be made to release, by giving back everything
    // reserved and returning everything stored, is no more than it holds.
    assert!(
        curve(&p).release_of(p.max_capacity - p.remaining_capacity) <= p.collateral,
        "{label}: release"
    );
    chain.finish_block();
    assert!(
        super::chain::check_disk_invariant(label, chain),
        "{label}: bytes stored and bytes counted differ"
    );
}

// ---------------------------------------------------------------------
// The four movements
// ---------------------------------------------------------------------

// RESERVE n: R += n; C += curve cost; n bytes taken, collateral += curve
// cost; the payer's fuel -= curve cost + surge fee (none on a quiet chain).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn reserve(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let n = 10_000u64;
    let quoted = quote_cost(&chain, ALICE, n);
    let ran = run(&chain, vec![buy(ALICE, n)]);
    let cost = curve(&ran.before.0).cost_of(n);
    println!(
        "RESERVE {n} bytes: curve cost {cost}, quoted {quoted}, spot {} per MB",
        ran.before.0.spot()
    );
    assert!(cost > 0);
    assert_eq!(ran.disk(), cost as i64, "curve cost, no surge");
    assert_eq!(ran.after.1.reserved, n);
    assert_eq!(ran.after.1.cost_basis, cost);
    assert_eq!(ran.after.1.paid, 0);
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral + cost);
    assert_eq!(ran.after.0.reserved, ran.before.0.reserved + n);
    assert_eq!(ran.after.0.remaining_capacity, left_after(&ran, n as i64));
    assert_eq!(
        ran.fees,
        ran.billed.net_cost + ran.billed.cpu_cost,
        "no fee from disk"
    );
    // Nothing was stored by her: no bytes added.
    assert_eq!((ran.billed.disk_added, ran.billed.disk_removed), (0, 0));
    // Her disk account, asked by her and by nobody else.
    let told: DiskAccount = ask(&chain, Wrapper::pack_from(ALICE).get_disk_account(ALICE));
    assert_eq!((told.reserved, told.paid, told.cost_basis), (n, 0, cost));
    let other = chain.run_action(
        RunMode::RPC,
        false,
        Wrapper::pack_from(BOB).get_disk_account(ALICE),
    );
    assert!(other.error_text().unwrap().contains("Unauthorized"));

    // One she cannot pay for is refused when the transaction is settled
    // (her fuel is asked for everything at once, refilled if need be).
    let refused = try_run(&chain, vec![buy(ALICE, 5_000_000_000)]);
    assert!(refused
        .trace
        .error_text()
        .unwrap()
        .contains("insufficient resource balance"));
    assert_eq!(
        super::helpers::refused_at(&refused.trace),
        super::helpers::at_settlement()
    );
    assert_eq!(refused.after.1, ran.after.1);
    // More than there is.
    assert!(try_run(&chain, vec![buy(ALICE, u64::MAX)])
        .trace
        .error_text()
        .unwrap()
        .contains("Insufficient Disk capacity"));
    assert!(try_run(&chain, vec![buy(ALICE, 0)]).trace.error.is_some());
    sound("reserve", &chain, token);
    Ok(())
}

// USE n, the reservation covers it: R -= n; P += n; C -= n x C / R; the
// curve does not move; no tokens.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn use_from_the_reservation(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let reserved = run(&chain, vec![buy(ALICE, 10_000)]).after.1;
    let n = row(3000);
    let ran = run(&chain, vec![put(ALICE, 1, 3000)]);
    let share = basis_share(n, reserved.reserved, reserved.cost_basis);
    println!(
        "USE {n} of {} reserved (basis {}): basis falls by {share}",
        reserved.reserved, reserved.cost_basis
    );
    assert_eq!(ran.disk(), 0, "no tokens");
    assert_eq!((ran.billed.disk_added, ran.billed.disk_removed), (n, 0));
    assert_eq!(ran.after.1.reserved, 10_000 - n);
    assert_eq!(ran.after.1.paid, n);
    assert_eq!(ran.after.1.cost_basis, reserved.cost_basis - share);
    // n x C / R, rounded up.
    assert_eq!(
        share,
        (n as u128 * reserved.cost_basis as u128).div_ceil(10_000) as u64
    );
    // The curve: not a byte, not a token (the system's bytes apart).
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral);
    assert_eq!(ran.after.0.remaining_capacity, left_after(&ran, 0));
    assert_eq!(ran.after.0.reserved, ran.before.0.reserved - n);
    assert_eq!(ran.fees, ran.billed.net_cost + ran.billed.cpu_cost);
    sound("use from the reservation", &chain, token);
    Ok(())
}

// USE n, m of them beyond the reservation: R = 0; C = 0; P += n; m bytes
// taken, collateral += curve cost of m; the payer pays the curve cost of m.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn use_beyond_the_reservation(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    run(&chain, vec![buy(ALICE, 1000)]);
    let n = row(3000);
    let m = n - 1000;
    let ran = run(&chain, vec![put(ALICE, 1, 3000)]);
    let cost = curve(&ran.before.0).cost_of(m);
    println!("USE {n}, {m} beyond the reservation: curve cost {cost}");
    assert_eq!(ran.disk(), cost as i64);
    assert_eq!(
        (
            ran.after.1.reserved,
            ran.after.1.cost_basis,
            ran.after.1.paid
        ),
        (0, 0, n)
    );
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral + cost);
    assert_eq!(ran.after.0.reserved, ran.before.0.reserved - 1000);
    assert_eq!(ran.after.0.remaining_capacity, left_after(&ran, m as i64));

    // With no reservation at all: all from the market, and it is what
    // `get_disk_cost` said (VS-O20).
    let n2 = row(700);
    let ran = run(&chain, vec![put(ALICE, 2, 700)]);
    assert_eq!(ran.disk(), curve(&ran.before.0).cost_of(n2) as i64);
    assert_eq!(ran.after.1.paid, n + n2);
    sound("use beyond the reservation", &chain, token);
    Ok(())
}

// FREE n, of which c = min(n, P) are the account's own: R += c; P -= c;
// C += c x U / P; U -= c x U / P; no tokens. The other n - c go to the pool.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn free(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let n = row(3000);
    let wrote = run(&chain, vec![put(ALICE, 1, 3000)]);
    let paid = wrote.disk() as u64;
    assert_eq!(wrote.after.1.paid, n);

    // She removes the row she paid for: all her own.
    let ran = run(&chain, vec![remove(ALICE, 1)]);
    // At her own cost: all of her bytes paid for, so all of her cost in use.
    assert_eq!(ran.before.1.cost_in_use, paid);
    let value = in_use_share(n, ran.before.1.paid, ran.before.1.cost_in_use);
    println!("FREE {n} bytes she paid {paid} for: back in her reservation at a basis of {value}, her own cost (spot now {} per MB)", ran.before.0.spot());
    assert_eq!(ran.disk(), 0, "no tokens are paid for a free");
    assert_eq!((ran.billed.disk_added, ran.billed.disk_removed), (0, n));
    assert_eq!(
        (
            ran.after.1.reserved,
            ran.after.1.paid,
            ran.after.1.cost_basis
        ),
        (n, 0, value)
    );
    assert_eq!(
        (value, ran.after.1.cost_in_use),
        (paid, 0),
        "she stands as she did before she used them"
    );
    assert_eq!(
        ran.after.0.collateral, ran.before.0.collateral,
        "the curve is not touched"
    );
    assert_eq!(ran.after.0.remaining_capacity, left_after(&ran, 0));
    assert_eq!(ran.after.0.reserved, ran.before.0.reserved + n);
    assert_eq!(ran.fees, ran.billed.net_cost + ran.billed.cpu_cost);

    // Bob, who has stored nothing, removes a row alice paid for: P = 0,
    // so c = 0. All of it goes to the pool; bob is
    // credited nothing; the curve is not touched and no tokens move.
    let n2 = row(5000);
    run(&chain, vec![put(ALICE, 2, 5000)]);
    let ran = run(&chain, vec![remove(BOB, 2)]);
    println!("FREE {n2} bytes by an account that paid for none: to the pool");
    assert_eq!(ran.disk(), 0);
    assert_eq!(
        (
            ran.after.1.reserved,
            ran.after.1.paid,
            ran.after.1.cost_basis
        ),
        (0, 0, 0)
    );
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral);
    assert_eq!(ran.after.0.remaining_capacity, left_after(&ran, 0));
    assert_eq!(
        ran.fees,
        ran.billed.net_cost + ran.billed.cpu_cost,
        "nothing to the fee receiver"
    );
    let held = pool(&chain);
    assert_eq!(held.bytes, n2);
    // Allocated and not stored: counted with the reserved bytes.
    assert_eq!(ran.after.0.reserved, ran.before.0.reserved + n2);
    // The bytes are still alice's count, and all of the deposit accrues
    // to her: she is the only account that has paid for a byte.
    assert_eq!(per(&chain, ALICE), (n2, n2, 0));
    sound("free", &chain, token);
    Ok(())
}

// GIVE BACK n: R -= n; C -= n x C / R; n bytes returned, collateral -=
// what the curve releases; the payer's fuel += the lesser of n x (C / R)
// x 0.9 and what the curve releases; the rest is the fee receiver's.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn give_back(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let bought = run(&chain, vec![buy(ALICE, 10_000)]);
    let cost = bought.disk() as u64;
    let n = 4000u64;
    let quoted = quote_give_back(&chain, ALICE, n);
    let ran = run(&chain, vec![sell(ALICE, n)]);
    let share = basis_share(n, 10_000, cost);
    let released = curve(&ran.before.0).release_of(n);
    let (paid, fee) = give_back_split(share, released, 100_000);
    println!("GIVE BACK {n} of 10000 (basis {cost}): share {share}, the curve releases {released}, she is paid {paid}, fee receiver {fee}; quoted {quoted}");
    assert_eq!(ran.disk(), -(paid as i64));
    assert_eq!(paid, share - share.div_ceil(10), "cost less a tenth");
    assert_eq!(
        (ran.after.1.reserved, ran.after.1.cost_basis),
        (10_000 - n, cost - share)
    );
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral - released);
    assert_eq!(ran.after.0.reserved, ran.before.0.reserved - n);
    assert_eq!(
        ran.after.0.remaining_capacity,
        left_after(&ran, -(n as i64))
    );
    assert_eq!(ran.fees, ran.billed.net_cost + ran.billed.cpu_cost + fee);
    assert_eq!(
        paid + fee,
        released,
        "everything the curve released went to one of the two"
    );
    // The quote, asked a block before (the curve moved by the system's
    // few hundred bytes since): the same to a unit.
    assert!(quoted.abs_diff(paid) <= 1, "quoted {quoted}, paid {paid}");

    // More than she has reserved is refused; the rest is given back whole.
    assert!(try_run(&chain, vec![sell(ALICE, 6001)])
        .trace
        .error_text()
        .unwrap()
        .contains("more than the account has reserved"));
    let rest = run(&chain, vec![sell(ALICE, 6000)]);
    assert_eq!((rest.after.1.reserved, rest.after.1.cost_basis), (0, 0));
    assert!(try_run(&chain, vec![sell(ALICE, 1)]).trace.error.is_some());
    // Reserve and give back: she got back nine tenths, never more.
    let back = (-ran.disk() - rest.disk()) as u64;
    println!(
        "reserved for {cost}, gave back for {back}: {:.4}",
        back as f64 / cost as f64
    );
    assert!(back * 10 <= cost * 9);
    sound("give back", &chain, token);
    Ok(())
}

// ---------------------------------------------------------------------
// Netting
// ---------------------------------------------------------------------

// WITHIN A ROOT ACTION, up to P, bytes added and removed cancel with no
// change to the reservation or its basis; only the net is used or freed.
// (One root action here is one action of the transaction.) A row changed
// in place counts only the change in its size.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn netting_within_a_root_action(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    run(&chain, vec![put(ALICE, 1, 3000)]);
    run(&chain, vec![buy(ALICE, 500)]);
    let held = disk_of(&chain, ALICE);
    assert_eq!((held.paid, held.reserved), (row(3000), 500));

    // In place, the same size: nothing is added or removed at all.
    let same = run(&chain, vec![put(ALICE, 1, 3000)]);
    assert_eq!(
        (
            same.billed.disk_added,
            same.billed.disk_removed,
            same.disk()
        ),
        (0, 0, 0)
    );
    assert_eq!(same.after.1, held);
    // In place, 1000 larger: 1000 added; 500 from the reservation, 500
    // from the market.
    let grown = run(&chain, vec![put(ALICE, 1, 4000)]);
    assert_eq!(
        (grown.billed.disk_added, grown.billed.disk_removed),
        (1000, 0)
    );
    assert_eq!(grown.disk(), curve(&grown.before.0).cost_of(500) as i64);
    assert_eq!(
        (
            grown.after.1.paid,
            grown.after.1.reserved,
            grown.after.1.cost_basis
        ),
        (row(4000), 0, 0)
    );
    sound("netting within a root action", &chain, token);
    Ok(())
}

// ACROSS ROOT ACTIONS each net is applied in order. A FREE FOLLOWED BY A
// USE: the use draws on what was credited; no tokens (VS-R23).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_free_followed_by_a_use_costs_no_tokens(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let n = row(3000);
    run(&chain, vec![put(ALICE, 1, 3000)]);

    // In one transaction: root action 1 removes the row, root action 2
    // writes one of the same cost under another key.
    let ran = run(&chain, vec![remove(ALICE, 1), put(ALICE, 2, 3000)]);
    println!(
        "FREE THEN USE {n} bytes in one transaction: disk cost {}",
        ran.disk()
    );
    assert_eq!((ran.billed.disk_added, ran.billed.disk_removed), (n, n));
    assert_eq!(
        ran.disk(),
        0,
        "freeing disk and using the same amount again costs no tokens"
    );
    assert_eq!(
        (
            ran.after.1.reserved,
            ran.after.1.cost_basis,
            ran.after.1.paid
        ),
        (0, 0, n)
    );
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral);

    // In two transactions: the same.
    let freed = run(&chain, vec![remove(ALICE, 2)]);
    assert_eq!(
        (freed.disk(), freed.after.1.reserved, freed.after.1.paid),
        (0, n, 0)
    );
    let used = run(&chain, vec![put(ALICE, 3, 3000)]);
    assert_eq!(used.disk(), 0);
    assert_eq!(
        (
            used.after.1.reserved,
            used.after.1.cost_basis,
            used.after.1.paid
        ),
        (0, 0, n)
    );
    sound("free then use", &chain, token);
    Ok(())
}

// A USE FOLLOWED BY A FREE: the use is paid for; the free returns to the
// reservation at the account's average cost of its bytes in use. The
// account holds the bytes and has lost no disk.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_use_followed_by_a_free_is_paid_for(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let n = row(3000);
    run(&chain, vec![put(ALICE, 1, 3000)]);

    // Root action 1 writes a new row, root action 2 removes the old one.
    let ran = run(&chain, vec![put(ALICE, 2, 3000), remove(ALICE, 1)]);
    let cost = curve(&ran.before.0).cost_of(n);
    // After the use she has paid for 2n at what the two rows cost her;
    // the n freed take half of that with them.
    let value = (ran.before.1.cost_in_use + cost) / 2;
    println!("USE THEN FREE {n} bytes in one transaction: paid {cost}, holds {n} reserved at a basis of {value}, her average cost");
    assert_eq!(ran.disk(), cost as i64, "the use is paid for");
    assert_eq!(
        (
            ran.after.1.reserved,
            ran.after.1.cost_basis,
            ran.after.1.paid
        ),
        (n, value, n)
    );
    assert_eq!(
        ran.after.1.cost_in_use,
        ran.before.1.cost_in_use + cost - value
    );
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral + cost);
    sound("use then free", &chain, token);
    Ok(())
}

// WITHIN A ROOT ACTION, with a bytes added and r removed and P the payer's
// bytes paid for: c = min(r, P) are the payer's own; the other r - c go
// to the pool; the net a - c is used if above zero and freed if below.
// Up to P, bytes added and removed cancel. Rows another account paid for
// do not cover what the payer adds.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn within_a_root_action_only_the_payers_own_bytes_cancel(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let dave = account!("dave");
    let token = setup_with(&chain, &[ALICE, BOB, dave], 20_000_0000);
    let n = row(3000);
    let swap = |who: AccountNumber, from: u8, to: u8, value: u32| {
        Storage::pack_from(who).swap(from, to, 20, value)
    };

    // Alice has paid for n. She replaces her row by another of the same
    // cost IN ONE ROOT ACTION (`swap` removes one row and writes another):
    // a = r = n, c = n: everything cancels. No tokens, no change to her
    // reservation or its basis, the curve untouched.
    run(&chain, vec![put(ALICE, 1, 3000)]);
    let ran = run(&chain, vec![swap(ALICE, 1, 2, 3000)]);
    assert_eq!(
        (ran.billed.disk_added, ran.billed.disk_removed, ran.disk()),
        (n, n, 0)
    );
    assert_eq!(ran.after.1, ran.before.1);
    assert_eq!(ran.after.0.collateral, ran.before.0.collateral);
    assert_eq!(ran.fees, ran.billed.net_cost + ran.billed.cpu_cost);
    // For a larger row: the net 2000 is used. For a smaller: freed.
    let ran = run(&chain, vec![swap(ALICE, 2, 3, 5000)]);
    assert_eq!(ran.disk(), curve(&ran.before.0).cost_of(2000) as i64);
    assert_eq!(ran.after.1.paid, n + 2000);
    let ran = run(&chain, vec![swap(ALICE, 3, 4, 1000)]);
    assert_eq!(
        (ran.disk(), ran.after.1.reserved, ran.after.1.paid),
        (0, 4000, row(1000))
    );
    assert_eq!(
        ran.after.1.cost_basis,
        in_use_share(4000, ran.before.1.paid, ran.before.1.cost_in_use)
    );
    assert_eq!(pool(&chain).bytes, 0, "nothing of this went to the pool");

    // Bob has paid for nothing. He replaces alice's row by one of his own
    // of the same cost in one root action: a = r = n1, P = 0, so c = 0.
    // His n1 are bought from the market, and the n1 removed go to the pool.
    let n1 = row(1000);
    let ran = run(&chain, vec![swap(BOB, 4, 5, 1000)]);
    let cost = curve(&ran.before.0).cost_of(n1);
    assert_eq!((ran.billed.disk_added, ran.billed.disk_removed), (n1, n1));
    println!("P = 0: removes {n1} of another's and adds {n1} in one root action: pays {cost} to the market; {n1} bytes to the pool");
    assert_eq!(
        ran.disk(),
        cost as i64,
        "he takes what he writes from the market"
    );
    assert_eq!((ran.after.1.reserved, ran.after.1.paid), (0, n1));
    assert_eq!(ran.fees, ran.billed.net_cost + ran.billed.cpu_cost);
    assert_eq!(ran.after.0.remaining_capacity, left_after(&ran, n1 as i64));
    // The deposit was divided between the two accounts that have paid for
    // bytes, alice (n1) and bob (n1 now): half each.
    assert_eq!(pool(&chain).bytes, n1);
    assert_eq!(per(&chain, ALICE), (n1, n1 / 2, 4000));
    assert_eq!(per(&chain, BOB), (n1, n1 / 2, 0));

    // VS-O36, AS SPECIFIED AND OPEN: a root action that adds a row and
    // removes it again pays for the part beyond what its payer has paid
    // for, though nothing is left stored.
    let big = row(20_000);
    let ran = run(&chain, vec![Storage::pack_from(dave).flash(9, 20, 20_000)]);
    println!(
        "VS-O36: adds and removes {big} bytes in one root action with nothing paid for: disk cost {} (the market's price of {big}); {big} bytes go to the pool; nothing is left stored",
        ran.disk()
    );
    assert_eq!((ran.billed.disk_added, ran.billed.disk_removed), (big, big));
    assert_eq!(ran.disk(), curve(&ran.before.0).cost_of(big) as i64);
    assert_eq!(
        ran.after.1.paid, big,
        "his bytes paid for grow by what he bought, as for any use"
    );
    assert_eq!(pool(&chain).bytes, n1 + big);
    assert_eq!(
        ran.after.0.used() as i64,
        ran.before.0.used() as i64 + ran.system
    );
    sound("within a root action", &chain, token);
    Ok(())
}

// ---------------------------------------------------------------------
// The pool of freed bytes: the three tables of the specification
// ---------------------------------------------------------------------

// THE WHOLE OF AN ACCOUNT'S ROWS REMOVED BY ANOTHER. A pays for rows; B,
// which has paid for nothing, removes them.
//
// | Step                         | A: P, E, R | B: P, E, R | Pool B |
// | A writes n                   | n, 0, 0    | 0, 0, 0    | 0      |
// | B removes them               | n, n, 0    | 0, 0, 0    | n      |
// | A's next transaction starts  | 0, 0, n    | 0, 0, 0    | 0      |
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn pool_the_whole_of_an_accounts_rows_removed_by_another(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let n = row(10_000);
    let (a, b) = (ALICE, BOB);
    let wrote = run(&chain, vec![put(a, 1, 10_000)]);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((n, 0, 0), (0, 0, 0), 0)
    );

    let removed = run(&chain, vec![remove(b, 1)]);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((n, n, 0), (0, 0, 0), n)
    );
    assert_eq!(removed.disk(), 0);
    assert_eq!(
        removed.after.0.collateral, removed.before.0.collateral,
        "the curve releases nothing"
    );

    // VS-O38, OPEN: until A transacts the bytes sit in the pool: allocated,
    // stored by nobody, usable by nobody.
    let p = pricing(&chain);
    println!(
        "VS-O38: {n} bytes accrued to an account that has not transacted since: pool {} bytes, counted as allocated ({} reserved and pooled); they stay so for as long as it does not transact",
        pool(&chain).bytes, p.reserved
    );
    for _ in 0..20 {
        chain.start_block();
        chain.finish_block();
    }
    assert_eq!((per(&chain, a), pool(&chain).bytes), ((n, n, 0), n));

    let ran = transacts(&chain, a);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((0, 0, n), (0, 0, 0), 0)
    );
    // A stands as if it had removed its own rows: the reservation's basis
    // is what the rows cost it. No tokens moved.
    assert_eq!(ran.after.1.cost_basis, wrote.disk() as u64);
    assert_eq!(ran.after.1.cost_in_use, 0);
    assert_eq!(ran.disk(), 0);
    println!("POOL 1: A paid {} for {n} bytes; B removed them; A's next transaction left it {n} reserved at a basis of {}", wrote.disk(), ran.after.1.cost_basis);
    // Redeeming gave reserved bytes: storing n again costs her nothing.
    let again = run(&chain, vec![put(a, 2, 10_000)]);
    assert_eq!((again.disk(), per(&chain, a)), (0, (n, 0, 0)));
    sound("pool 1", &chain, token);
    Ok(())
}

// TWO ACCOUNTS' ROWS REMOVED BY A THIRD. A and B each pay for n. C, which
// has paid for nothing, removes all 2n.
//
// | Step                         | A: P, E, R | B: P, E, R | Pool B |
// | C removes 2n. Divided n, n   | n, n, 0    | n, n, 0    | 2n     |
// | A's next transaction starts  | 0, 0, n    | n, n, 0    | n      |
// | B's next transaction starts  | 0, 0, n    | 0, 0, n    | 0      |
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn pool_two_accounts_rows_removed_by_a_third(chain: Chain) -> Result<(), psibase::Error> {
    let c = account!("carol");
    let token = setup_with(&chain, &[ALICE, BOB, c], 20_000_0000);
    let n = row(5000);
    let (a, b) = (ALICE, BOB);
    let cost_a = run(&chain, vec![put(a, 1, 5000)]).disk() as u64;
    let cost_b = run(&chain, vec![put(b, 2, 5000)]).disk() as u64;

    // (One root action removes both rows' worth: two actions, each all
    // beyond C's own, deposited one after the other; each divided n/2, n/2.)
    let removed = run(&chain, vec![remove(c, 1), remove(c, 2)]);
    assert_eq!(removed.disk(), 0);
    assert_eq!(
        (per(&chain, a), per(&chain, b), per(&chain, c)),
        ((n, n, 0), (n, n, 0), (0, 0, 0))
    );
    assert_eq!(pool(&chain).bytes, 2 * n);

    let ran = transacts(&chain, a);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((0, 0, n), (n, n, 0), n)
    );
    assert_eq!(ran.after.1.cost_basis, cost_a, "at her own cost");
    transacts(&chain, b);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((0, 0, n), (0, 0, n), 0)
    );
    assert_eq!(disk_of(&chain, b).cost_basis, cost_b, "at his own cost");
    println!("POOL 2: 2 x {n} bytes removed by a third account: each of the two that paid has {n} reserved at what it paid ({cost_a}, {cost_b})");
    sound("pool 2", &chain, token);
    Ok(())
}

// ONE ACCOUNT'S ROWS REMOVED, ANOTHER'S LEFT. A and B each pay for n. C
// removes A's rows only.
//
// | Step                                   | A: P, E, R     | B: P, E, R     | Pool B |
// | C removes A's n. Divided n/2 and n/2   | n, n/2, 0      | n, n/2, 0      | n      |
// | Each transacts                         | n/2, 0, n/2    | n/2, 0, n/2    | 0      |
// | B removes its own n: n/2 own, n/2 pooled | n/2, n/2, n/2 | 0, 0, n       | n/2    |
// | A transacts                            | 0, 0, n        | 0, 0, n        | 0      |
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn pool_one_accounts_rows_removed_anothers_left(chain: Chain) -> Result<(), psibase::Error> {
    let c = account!("carol");
    let token = setup_with(&chain, &[ALICE, BOB, c], 20_000_0000);
    let n = row(5000);
    let h = n / 2;
    assert_eq!(h * 2, n);
    let (a, b) = (ALICE, BOB);
    run(&chain, vec![put(a, 1, 5000)]);
    run(&chain, vec![put(b, 2, 5000)]);

    run(&chain, vec![remove(c, 1)]);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((n, h, 0), (n, h, 0), n)
    );

    transacts(&chain, a);
    transacts(&chain, b);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((h, 0, h), (h, 0, h), 0)
    );

    // B removes its own row of n: h are its own, h are deposited. Only A
    // has bytes paid for.
    let ran = run(&chain, vec![remove(b, 2)]);
    assert_eq!(ran.disk(), 0);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((h, h, h), (0, 0, n), h)
    );

    transacts(&chain, a);
    assert_eq!(
        (per(&chain, a), per(&chain, b), pool(&chain).bytes),
        ((0, 0, n), (0, 0, n), 0)
    );
    println!("POOL 3: B was credited early for half of rows it still held, and A late by the same amount: each ends with {n} reserved");
    assert_eq!(per(&chain, c), (0, 0, 0));
    sound("pool 3", &chain, token);
    Ok(())
}

// ROUNDING IS AGAINST THE ACCOUNTS, AND NO ACCOUNT THAT HAS PAID FOR
// NOTHING IS CREDITED. A small deposit against a large sum of bytes paid
// for, and bytes paid for that do not divide.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn pool_division_rounds_against_the_accounts(chain: Chain) -> Result<(), psibase::Error> {
    use crate::tables::disk::{accrues, divide, FIGURE_ONE};
    // The arithmetic alone. 256 bytes among 19 GB of bytes paid for: all
    // but a byte is divided, and the byte is carried.
    let rise = divide(256, 19_000_000_000);
    assert!(rise > 0);
    // An account with a megabyte of the 19 GB gets its part rounded down:
    // 256 x 1e6 / 19e9 = 0.0135 bytes: nothing, this time.
    assert_eq!(accrues(1_000_000, rise), 0);
    // After 100 such deposits its figure has risen by 1.35 bytes: one byte.
    assert_eq!(accrues(1_000_000, rise * 100), 1);
    // Three equal accounts and a deposit of 100: 33 each; one byte stays
    // in the pool, no account's.
    let rise = divide(100, 3000);
    assert_eq!(3 * accrues(1000, rise), 99);
    // Two deposits brought up to date at once are never more than the
    // two together (a remainder is not divided twice).
    let (first, second) = (divide(1, 3), divide(1, 3));
    assert!(accrues(3, first + second) <= 2);
    assert_eq!(accrues(3, first) + accrues(3, second), 0);
    // Exact where it divides.
    assert_eq!(divide(10, 10), FIGURE_ONE);
    assert_eq!(divide(5, 10), FIGURE_ONE / 2);
    assert_eq!(divide(7, 0), 0);

    // On a chain: three accounts with one small row, two of them and one
    // of 5000 bytes of value paid for (33, 66 and 5156 bytes); a fourth
    // removes a small row.
    let (c, d) = (account!("carol"), account!("dave"));
    let token = setup_with(&chain, &[ALICE, BOB, c, d], 20_000_0000);
    run(&chain, vec![put(ALICE, 1, 0)]);
    run(&chain, vec![put(BOB, 2, 0), put(BOB, 3, 0)]);
    run(&chain, vec![put(c, 4, 5000)]);
    run(&chain, vec![remove(d, 1)]);
    let small = row(0);
    assert_eq!((small, row(5000)), (33, 5156));
    let total = small + 2 * small + row(5000);
    let shares = [per(&chain, ALICE).1, per(&chain, BOB).1, per(&chain, c).1];
    let exact = [small, 2 * small, row(5000)].map(|paid| (small * paid) as f64 / total as f64);
    let held = pool(&chain);
    println!("POOL ROUNDING: {small} bytes among {total} paid for: accrued {shares:?} (exactly {exact:.3?}); {} of the pool's {} bytes are no account's", small - shares.iter().sum::<u64>(), held.bytes);
    for (share, exact) in shares.iter().zip(exact) {
        assert!((*share as f64) <= exact && exact - (*share as f64) < 1.0);
    }
    assert!(shares.iter().sum::<u64>() <= small);
    assert_eq!(per(&chain, d), (0, 0, 0));
    sound("pool rounding", &chain, token);
    Ok(())
}

// ---------------------------------------------------------------------
// Parameters, the collateral, the index
// ---------------------------------------------------------------------

#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_parameters_are_the_services_to_set(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let now: DiskParams = ask(&chain, Wrapper::pack_from(ALICE).get_disk_params());
    assert_eq!(now, DiskParams::default());
    println!("DEFAULT PARAMETERS {now:?}");
    assert_error(
        Wrapper::push_from(&chain, ALICE).set_disk_params(now),
        "Unauthorized",
    );
    let changed = DiskParams {
        give_back_fee_ppm: 200_000,
        surge_target_rate: 5000,
        surge_blocks_avg: 3,
        surge_idle_ppm: 100_000,
        surge_congested_ppm: 900_000,
        surge_doubling_sec: 100,
        surge_halving_sec: 200,
        acct_window_blocks: 50,
        acct_allowance: 9000,
        acct_factor_ppm: 2_000_000,
        index_window_blocks: 160,
    };
    set_params(&chain, changed);
    assert_eq!(
        ask::<DiskParams>(&chain, Wrapper::pack_from(ALICE).get_disk_params()),
        changed
    );
    for bad in [
        DiskParams {
            give_back_fee_ppm: 1_000_001,
            ..changed
        },
        DiskParams {
            surge_blocks_avg: 0,
            ..changed
        },
        DiskParams {
            surge_idle_ppm: 900_000,
            ..changed
        },
        DiskParams {
            surge_doubling_sec: 0,
            ..changed
        },
        DiskParams {
            surge_halving_sec: 0,
            ..changed
        },
        DiskParams {
            acct_window_blocks: 0,
            ..changed
        },
        DiskParams {
            index_window_blocks: 0,
            ..changed
        },
    ] {
        let refused = chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .set_disk_params(bad);
        assert!(refused.trace.error.is_some(), "{bad:?}");
    }
    // AT MOST 255 BLOCKS FOR THE SURGE'S AVERAGE (gofractally/psibase#3478):
    // what bringing the figures up to a block costs is bounded by it
    // (`roll::MOST_SINGLE_STEPS`). 255 is taken; 256 is refused, in words.
    set_params(
        &chain,
        DiskParams {
            surge_blocks_avg: 255,
            ..changed
        },
    );
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .set_disk_params(DiskParams {
                surge_blocks_avg: 256,
                ..changed
            }),
        crate::tables::disk::SURGE_BLOCKS_AVG_TOO_MANY,
    );
    assert_eq!(
        ask::<DiskParams>(&chain, Wrapper::pack_from(ALICE).get_disk_params()).surge_blocks_avg,
        255
    );
    set_params(&chain, changed);
    // The changed fee is what a give-back uses.
    let n = row(3000);
    let paid = run(&chain, vec![put(ALICE, 1, 3000)]).disk() as u64;
    let freed = run(&chain, vec![remove(ALICE, 1)]);
    assert_eq!(freed.after.1.cost_basis, paid);
    let basis = freed.after.1.cost_basis;
    let sold = run(&chain, vec![sell(ALICE, n)]);
    assert_eq!(-sold.disk(), (basis - basis.div_ceil(5)) as i64);
    Ok(())
}

// BYTES NOBODY PAID FOR move the bytes left alone, and are counted. The
// collateral is what was paid in less what was paid out, nothing else.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn bytes_nobody_paid_for_move_the_bytes_left_alone(chain: Chain) -> Result<(), psibase::Error> {
    // Before billing: everything is unpaid, and nothing is held.
    let token = initial_setup(&chain)?;
    Wrapper::push(&chain).init().get()?;
    chain.finish_block();
    let p = pricing(&chain);
    println!(
        "AT INIT: capacity {}, stored {} (all unpaid: {}), collateral {}",
        p.max_capacity,
        p.used(),
        p.unpaid,
        p.collateral
    );
    assert_eq!((p.collateral, p.reserved), (0, 0));
    assert_eq!(p.unpaid, p.used());
    assert!(super::chain::check_disk_invariant("at init", &chain));
    // A transaction while billing is off: its bytes are unpaid too.
    let before = pricing(&chain);
    Storage::push_from(&chain, ALICE).put(1, 20, 50_000).get()?;
    chain.finish_block();
    let after = pricing(&chain);
    assert_eq!(after.collateral, 0);
    assert!(after.unpaid >= before.unpaid + row(50_000));
    assert_eq!(after.unpaid, after.used());
    assert!(
        after.spot() > before.spot(),
        "the price rose: less is left, and no more is held"
    );

    let _ = token;
    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_collateral_is_what_was_paid_in_less_what_was_paid_out(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    // (What setting up paid in.)
    let start = pricing(&chain);
    let mut paid_in = start.collateral as i64;
    for (id, value) in [(1u8, 3000u32), (2, 9000), (3, 100)] {
        let ran = run(&chain, vec![put(ALICE, id, value)]);
        paid_in += ran.disk();
        assert_eq!(pricing(&chain).collateral as i64, paid_in);
        // Unpaid bytes moved only by the system's.
        assert_eq!(
            ran.after.0.unpaid as i64,
            ran.before.0.unpaid as i64 + ran.system
        );
    }
    // She frees everything (no token moves), reserves more, gives it all
    // back: the collateral falls by what the curve released, to nothing
    // more than a rounding.
    run(
        &chain,
        vec![remove(ALICE, 1), remove(ALICE, 2), remove(ALICE, 3)],
    );
    assert_eq!(pricing(&chain).collateral as i64, paid_in);
    let all = disk_of(&chain, ALICE).reserved;
    let ran = run(&chain, vec![sell(ALICE, all)]);
    let released = curve(&ran.before.0).release_of(all);
    assert_eq!(ran.after.0.collateral as i64, paid_in - released as i64);
    println!(
        "paid in {paid_in}; all {all} bytes given back: released {released}, collateral left {}",
        ran.after.0.collateral
    );
    // The system stored bytes meanwhile, so the price is a little higher
    // than when she bought and the curve would release more than it
    // holds: it releases what it holds.
    assert!(released as i64 <= paid_in);
    sound("collateral", &chain, token);
    Ok(())
}

// THE INDEX: the spot price at each block's start, summed; the index is
// the average over the window.
//
// The sum takes a block's price in WHEN THE FIGURES ARE BROUGHT UP TO
// THAT BLOCK: by the block's first billed transaction, which writes them,
// or in memory for whoever asks before it (gofractally/psibase#3478). So
// the index is asked of the service in the block being built
// (`get_disk_index`), and what it must answer is kept here BLOCK BY
// BLOCK, the way a block's start left it: the sum (`sum`), and the points
// kept of it (`points_after_a_block`). The rows are compared where a
// transaction has just written them.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_index_is_the_spot_price_averaged_over_the_window(
    chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    // A CHAIN YOUNGER THAN THE WINDOW (a day, by default): the index is
    // the average over the blocks there are since billing was set up, and
    // so near the spot price; not the price of before the token was
    // named, when the budget had no bound.
    {
        chain.start_block();
        let index: DiskIndex = ask(&chain, Wrapper::pack_from(BOB).get_disk_index());
        let points = index_points(&chain);
        assert_eq!(points.len(), 1, "one point, where billing was set up");
        assert_eq!(
            index.block,
            block_being_built(&chain),
            "the index is of the block it is asked in"
        );
        let age = index.block - points[0].block;
        assert!(
            age > 0 && age < index.window_blocks,
            "the chain is {age} blocks old"
        );
        assert_eq!(
            index.index,
            index.cumulative.wrapping_sub(points[0].cumulative) / age as u64
        );
        println!(
            "INDEX on a chain {age} blocks old (window {}): {} per MB; spot {}",
            index.window_blocks, index.index, index.spot
        );
        assert!(
            index.index.abs_diff(index.spot) <= index.spot / 1000,
            "{} against a spot price of {}",
            index.index,
            index.spot
        );
        chain.finish_block();
    }
    set_params(
        &chain,
        DiskParams {
            index_window_blocks: 32,
            ..DiskParams::default()
        },
    );
    no_surge_keep_index(&chain);
    chain.finish_block();
    let mut spots = Vec::new();
    let mut spans = Vec::new();
    // The rows are of the block the transaction that set the parameters
    // was in: the sum and the points are kept on from there.
    let row = surge(&chain);
    let (mut block, mut sum) = (row.block, row.cumulative);
    let mut points = index_points(&chain);
    // ONE BLOCK HAS PASSED SINCE: the tester starts a block after every
    // call it pushes for a test (`set_params`), and `finish_block` above
    // finished that one, with no transaction in it. No block's start is
    // reported to the service (gofractally/psibase#3478), so the rows
    // are not of it. Its start is counted here as the loop counts every
    // start: it read the price the block before left.
    {
        let spot = pricing(&chain).spot();
        block += 1;
        sum = sum.wrapping_add(spot);
        points_after_a_block(&mut points, 32, block, sum);
    }
    for i in 0..80u32 {
        // The price a block's start reads is the price the block before
        // left.
        let spot = pricing(&chain).spot();
        chain.start_block();
        block += 1;
        sum = sum.wrapping_add(spot);
        points_after_a_block(&mut points, 32, block, sum);
        assert_eq!(block, block_being_built(&chain), "block {i}");
        let index: DiskIndex = ask(&chain, Wrapper::pack_from(BOB).get_disk_index());
        assert_eq!((index.block, index.cumulative), (block, sum), "block {i}");
        spots.push((block, spot, sum));
        // WHAT `get_disk_index` ANSWERS AT EVERY AGE OF THE WINDOW: the
        // average from the oldest point kept that the window still holds.
        // Younger than the window (the first blocks after it was set):
        // over the blocks there are. At the window and past it: over the
        // last 30 to 32 blocks (a point is kept every 2).
        {
            let far = block.saturating_sub(32);
            let from = points
                .iter()
                .find(|p| p.block >= far)
                .or(points.last())
                .unwrap();
            let span = block - from.block;
            if span > 0 {
                assert_eq!(
                    index.index,
                    sum.wrapping_sub(from.cumulative) / span as u64,
                    "block {i}"
                );
                assert!(span <= 32, "block {i}: averaged over {span} blocks");
                assert!(
                    index.index.abs_diff(spot) <= spot / 1000,
                    "block {i}: {} against a spot of {spot}",
                    index.index
                );
            } else {
                assert_eq!(index.index, index.spot, "with no block yet: the spot price");
            }
            spans.push(span);
        }
        if i % 20 == 5 {
            // Something large moves the price. It is the first billed
            // transaction in 20 blocks: it writes the figures, brought up
            // over all of them at once, and they are what was kept here
            // block by block.
            push_actions(&chain, vec![buy(ALICE, 20_000)]);
            let row = surge(&chain);
            assert_eq!((row.block, row.cumulative), (block, sum), "block {i}");
            assert_eq!(index_points(&chain), points, "block {i}");
        }
        chain.finish_block();
    }
    println!("INDEX the blocks it was averaged over, block by block after the window was set to 32: {spans:?}");
    assert!(spans[0] < 32, "younger than the window");
    assert!(spans.contains(&32), "exactly at the window");
    assert!(
        spans[40..].iter().all(|s| (30..=32).contains(s)),
        "past it: the last 30 to 32 blocks"
    );
    let spot = pricing(&chain).spot();
    chain.start_block();
    block += 1;
    sum = sum.wrapping_add(spot);
    let index: DiskIndex = ask(&chain, Wrapper::pack_from(BOB).get_disk_index());
    assert_eq!(
        (index.block, index.cumulative, index.window_blocks),
        (block, sum, 32)
    );
    assert_eq!(index.spot, pricing(&chain).spot());
    // The window: the last 30 to 32 blocks (a point is kept every 2).
    let covered = (30..=32u32)
        .map(|blocks| {
            let from = spots
                .iter()
                .find(|(at, _, _)| *at == block - blocks)
                .unwrap()
                .2;
            sum.wrapping_sub(from) / blocks as u64
        })
        .collect::<Vec<_>>();
    println!(
        "INDEX {} per MB over 32 blocks; spot now {}; averages over 30..32 blocks {covered:?}",
        index.index, index.spot
    );
    assert!(
        covered.contains(&index.index),
        "{} is not one of {covered:?}",
        index.index
    );
    assert!(
        index.index < index.spot,
        "the price rose in the window: the average is under the price now"
    );
    Ok(())
}

/// THE POINTS OF THE INDEX'S RUNNING SUM AS ONE BLOCK'S START LEAVES THEM:
/// a point is added where the block is a sixteenth of the window or more
/// after the last one, and then the points the window has left behind
/// are dropped but one. (Block by block, as the test keeps them; the
/// service brings them up over any number of blocks at once.)
fn points_after_a_block(points: &mut Vec<IndexPoint>, window: u32, block: u32, cumulative: u64) {
    let step = (window / 16).max(1);
    if points.last().is_some_and(|last| block - last.block < step) {
        return;
    }
    points.push(IndexPoint { block, cumulative });
    let far = block.saturating_sub(window);
    while points.len() > 1 && points[1].block <= far {
        points.remove(0);
    }
}

fn no_surge_keep_index(chain: &Chain) {
    let now: DiskParams = ask(chain, Wrapper::pack_from(ALICE).get_disk_params());
    set_params(
        chain,
        DiskParams {
            surge_target_rate: 1 << 50,
            acct_factor_ppm: 0,
            ..now
        },
    );
}

// ---------------------------------------------------------------------
// The surge fee
// ---------------------------------------------------------------------

fn surge_params() -> DiskParams {
    DiskParams {
        surge_target_rate: 256,
        surge_blocks_avg: 2,
        surge_idle_ppm: 500_000,
        surge_congested_ppm: 1_000_000,
        surge_doubling_sec: 20,
        surge_halving_sec: 10,
        acct_window_blocks: 10,
        acct_allowance: 2000,
        acct_factor_ppm: 1_000_000,
        ..DiskParams::default()
    }
}

// A QUIET NETWORK PAYS NO SURGE: under the target rate and under the
// allowance, the price is the curve's.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_quiet_network_pays_no_surge(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    set_params(&chain, surge_params());
    for id in 0..12u8 {
        // 100 bytes a block on the market's count, under the target of 256.
        let ran = run(&chain, vec![buy(ALICE, 100)]);
        assert_eq!(surge(&chain).multiplier, SURGE_FLOOR, "block {id}");
        assert_eq!(ran.disk(), curve(&ran.before.0).cost_of(100) as i64);
        assert_eq!(ran.fees, ran.billed.net_cost + ran.billed.cpu_cost);
    }
    // Bytes used from a reservation and freed into one are not counted:
    // they do not change what is allocated.
    run(&chain, vec![put(ALICE, 1, 500)]);
    assert_eq!(surge(&chain).taken, 0);
    run(&chain, vec![remove(ALICE, 1)]);
    assert_eq!(surge(&chain).taken, 0);
    sound("quiet", &chain, token);
    Ok(())
}

// ONE ACCOUNT RUSHING pays its own surge at once, before it has moved the
// network's average.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn one_account_rushing_pays_its_own_surge_first(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    set_params(&chain, surge_params());
    // 6000 bytes at once, with an allowance of 2000: the average runs from
    // 0 to 6000, above the allowance for the last 4000; the mean excess
    // over the 6000 bytes is 4000^2 / (2 x 6000) = 1333, two thirds of the
    // allowance: she pays two thirds of the curve's price more.
    let ran = run(&chain, vec![buy(ALICE, 6000)]);
    let cost = curve(&ran.before.0).cost_of(6000);
    let own = account_surge(cost, 6000, 0, 2000, 1_000_000);
    println!(
        "RUSH by one account: curve {cost}, account surge {own}, network surge 0 (multiplier {})",
        surge(&chain).multiplier
    );
    assert_eq!(own, (cost as u128 * 1333 / 2000) as u64);
    assert_eq!(ran.disk(), (cost + own) as i64);
    assert_eq!(
        ran.after.1.cost_basis, cost,
        "the surge fee is in no cost basis"
    );
    assert_eq!(
        ran.after.0.collateral,
        ran.before.0.collateral + cost,
        "nor is it collateral"
    );
    assert_eq!(
        ran.fees,
        ran.billed.net_cost + ran.billed.cpu_cost + own,
        "it is the fee receiver's"
    );
    assert_eq!(ran.after.1.taken, 6000);
    // Bob, in the same block's wake, under his allowance: at that moment
    // the network's fee had not moved, and he would have paid the curve
    // alone. (The quote for him says so.)
    let s = surge(&chain);
    assert_eq!(s.multiplier, SURGE_FLOOR);

    // What she paid is what `get_disk_cost` says for her, and more than it
    // says for bob.
    chain.start_block();
    let (for_her, for_him) = (
        quote_cost(&chain, ALICE, 1000),
        quote_cost(&chain, BOB, 1000),
    );
    assert!(for_her > for_him, "{for_her} for her, {for_him} for him");

    // Giving it back returns none of the surge: nine tenths of the curve's
    // part at most (VS-R28).
    let back = run(&chain, vec![sell(ALICE, 6000)]);
    assert!(-back.disk() as u64 <= cost * 9 / 10);

    // DECAY: her average falls by 1/10 a block, and with it her surge.
    let then = disk_of(&chain, ALICE);
    for _ in 0..30 {
        chain.start_block();
        chain.finish_block();
    }
    chain.start_block();
    // (The block being built, from the node: the row is of the last
    // block that had a billed transaction, 31 blocks back.)
    let (block, window) = (block_being_built(&chain), surge(&chain).acct_window_blocks);
    let now = then.taken_at(block, window);
    println!(
        "her average: {} at block {}, {} at block {}",
        then.taken, then.last_block, now, block
    );
    assert!(now < 2000, "back under the allowance");
    let ran = run(&chain, vec![buy(ALICE, 100)]);
    let cost = curve(&ran.before.0).cost_of(100);
    let s = surge(&chain);
    let before = then.taken_at(s.block, s.acct_window_blocks);
    assert_eq!(account_surge(cost, 100, before, 2000, 1_000_000), 0);
    assert_eq!(ran.disk() as u64, cost + network_surge(cost, s.multiplier));
    sound("one account rushing", &chain, token);
    Ok(())
}

// THE SAME RUSH SPREAD OVER MANY ACCOUNTS: each stays under its allowance,
// but together they raise the network surge, which all of them pay; and
// it falls away when growth is flat.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_rush_over_many_accounts_raises_the_network_surge(chain: Chain) -> Result<(), psibase::Error> {
    let many = [
        ALICE,
        BOB,
        account!("carol"),
        account!("dave"),
        account!("erin"),
        account!("frank"),
    ];
    let token = setup_with(&chain, &many, 20_000_0000);
    set_params(&chain, surge_params());
    assert_eq!(surge(&chain).multiplier, SURGE_FLOOR);

    // Six accounts, 1000 bytes each, block after block: 6000 bytes a block
    // against a target of 256. Each is under its allowance of 2000 at
    // first; none pays a surge of its own in the first round.
    let mut seen = Vec::new();
    for round in 0..4 {
        chain.start_block();
        // (Asked of the service: before the block's first transaction the
        // row is of the block before.)
        let (multiplier, block) = surge_now(&chain);
        assert_eq!(block, block_being_built(&chain), "round {round}");
        seen.push(multiplier);
        let mut expected = Vec::new();
        for who in many {
            let before = (pricing(&chain), disk_of(&chain, who));
            let trace = push_actions(&chain, vec![buy(who, 1000)]);
            assert!(trace.error.is_none(), "{:?}", trace.error_text());
            let cost = curve(&before.0).cost_of(1000);
            let network = network_surge(cost, multiplier);
            let own = account_surge(cost, 1000, before.1.taken_at(block, 10), 2000, 1_000_000);
            assert_eq!(disk_of(&chain, who).cost_basis, before.1.cost_basis + cost);
            if round == 0 {
                assert_eq!(
                    (network, own),
                    (0, 0),
                    "nobody is over an allowance yet, and the network's fee has not moved"
                );
            }
            expected.push((who, cost + network + own));
        }
        // What each paid for disk: the curve, the network's, its own.
        let events = billing_events(&chain);
        for (who, disk) in expected {
            let told = events
                .ui
                .iter()
                .find(|(readers, _)| readers == &vec![who])
                .expect("told")
                .1;
            assert_eq!(told.disk_cost as u64, disk, "round {round}, {who}");
        }
    }
    // Quiet blocks for the average to be taken in.
    chain.start_block();
    chain.finish_block();
    chain.start_block();
    let raised = surge_now(&chain).0;
    seen.push(raised);
    println!("NETWORK SURGE multiplier at the start of each block of the rush: {seen:?} (floor {SURGE_FLOOR})");
    assert!(raised > SURGE_FLOOR, "the network's fee rose");
    assert!(
        seen[0] == SURGE_FLOOR && seen[1] == SURGE_FLOOR,
        "a block's rush shows from the block after next"
    );
    assert!(seen[2] > SURGE_FLOOR);
    assert!(seen.windows(2).all(|w| w[1] >= w[0]));

    // An ordinary user now: pays the network surge on bytes from the
    // market, and nothing more on bytes from a reservation.
    let zed = many[5];
    let reserved = disk_of(&chain, zed).reserved;
    let ran = run(&chain, vec![put(zed, 1, 500)]);
    assert!(reserved >= row(500));
    assert_eq!(
        ran.disk(),
        0,
        "bytes from its own reservation cost nothing more: that is what a reservation is for"
    );

    // DECAY: with growth flat the fee halves every 10 seconds, to nothing.
    for _ in 0..8 {
        chain.start_block();
        chain.finish_block();
    }
    let mut falling = vec![surge_now(&chain).0];
    for _ in 0..12 {
        for _ in 0..10 {
            chain.start_block();
            chain.finish_block();
        }
        chain.start_block();
        falling.push(surge_now(&chain).0);
        chain.finish_block();
    }
    println!("and every 10 blocks after it stopped: {falling:?}");
    assert!(falling.windows(2).all(|w| w[1] <= w[0]));
    assert_eq!(
        *falling.last().unwrap(),
        SURGE_FLOOR,
        "at its floor the fee is nothing"
    );
    let ran = run(&chain, vec![buy(account!("carol"), 100)]);
    assert_eq!(
        ran.disk() as u64,
        curve(&ran.before.0).cost_of(100),
        "the curve's price and nothing more"
    );
    sound("many accounts", &chain, token);
    Ok(())
}

// A GIVE-BACK COUNTS AS NEGATIVE in the network's measure; bytes that go
// to the pool are not counted.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn bytes_given_back_lower_the_measure_and_pooled_bytes_do_not(
    chain: Chain,
) -> Result<(), psibase::Error> {
    setup(&chain);
    set_params(&chain, surge_params());
    chain.start_block();
    let ok = |trace: TransactionTrace| assert!(trace.error.is_none(), "{:?}", trace.error_text());
    ok(push_actions(&chain, vec![buy(ALICE, 900)]));
    assert_eq!(surge(&chain).taken, 900);
    ok(push_actions(&chain, vec![sell(ALICE, 400)]));
    assert_eq!(surge(&chain).taken, 500);
    // Alice pays for a row; bob (P = 0) removes it: it goes to the pool,
    // which is not the market: the measure does not move.
    ok(push_actions(&chain, vec![put(ALICE, 1, 500)]));
    let taken = surge(&chain).taken;
    assert_eq!(
        taken,
        500 + (row(500) - 500) as i64,
        "500 from her reservation, the rest from the market"
    );
    // (The pool holds bytes already: the producer's proposal that set
    // the parameters removed rows it had not paid for.)
    let pooled = pool(&chain).bytes;
    ok(push_actions(&chain, vec![remove(BOB, 1)]));
    assert_eq!(surge(&chain).taken, taken);
    assert_eq!(pool(&chain).bytes, pooled + row(500));
    Ok(())
}

// ---------------------------------------------------------------------
// The estimate is the charge (VS-O20)
// ---------------------------------------------------------------------

#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_estimate_is_the_charge(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    set_params(&chain, surge_params());
    for (id, value) in [(1u8, 0u32), (2, 4), (3, 600), (4, 5000), (5, 12_000)] {
        // Asked in the block the transaction runs in, before it.
        chain.start_block();
        let bytes = row(value);
        let quoted = quote_cost(&chain, ALICE, bytes);
        let before = pricing(&chain);
        let trace = push_actions(&chain, vec![put(ALICE, id, value)]);
        assert!(trace.error.is_none(), "{:?}", trace.error_text());
        let told = billing_events(&chain).ui[0].1;
        println!(
            "ESTIMATE a row of {value} bytes of value ({bytes} billed): quoted {quoted}, charged {} (curve alone {})",
            told.disk_cost,
            curve(&before).cost_of(bytes)
        );
        assert_eq!(
            told.disk_cost as u64, quoted,
            "the estimate equals the charge at an unchanged curve"
        );
    }
    // An estimate from the row's key and value, not its billed bytes, is
    // low: for a small file by a great deal. (What VS-O20 saw.)
    let (by_length, by_cost) = (
        quote_cost(&chain, BOB, 20 + 600),
        quote_cost(&chain, BOB, row(600)),
    );
    println!("a row of 620 bytes of key and value: {by_length} by its length, {by_cost} by its billed bytes ({:.1}% low)",
        100.0 * (by_cost - by_length) as f64 / by_cost as f64);
    assert!(by_length < by_cost);
    Ok(())
}
