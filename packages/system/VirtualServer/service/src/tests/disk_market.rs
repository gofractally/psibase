//! WHAT HOLDING DISK PAYS, WHAT A TRANSACTION PAYS IN OVERHEAD, AND THE
//! BOOKS OVER A LONG RANDOM SEQUENCE (gofractally/psibase#2445).
//!
//! The tests here move the price of disk by having a rich account reserve
//! gigabytes, with the surge fee off (it would dwarf everything else, as
//! it is meant to), and print the tokens in and out of each strategy.

use super::disk::{
    ask, buy, curve, disk_of, no_surge, per, pool, pricing, put, quote_cost, remove, row, run,
    sell, set_params, setup_with, sound, surge, transacts, try_run, ALICE, BOB,
};
use super::helpers::{billing_events, buy_fuel, push_actions, send, ISSUER};
use crate::tables::disk::give_back_split;
use crate::tables::tables::{
    CapacityPricingTable, CreditTable, DiskAccountTable, FeesOwedTable, IndexPointsTable,
};
use crate::Wrapper;
use psibase::services::token_types::TID;
use psibase::services::tokens::{self, Address};
use psibase::services::virtual_server::DiskParams;
use psibase::{account, AccountNumber, Action, Chain, DbId, ServiceWrapper, Table};
use rand::{rngs::StdRng, Rng, SeedableRng};

type Storage = t_storage::Wrapper;
const WHALE: AccountNumber = account!("whale");

/// Billing on, the surge fee off, `who` and a whale with fuel.
fn market(chain: &Chain, who: &[AccountNumber]) -> TID {
    let mut all = who.to_vec();
    all.push(WHALE);
    let token = setup_with(chain, &all, 100_000_0000);
    no_surge(chain);
    // The whale: ten billion tokens of fuel.
    buy_fuel(chain, token, ISSUER, WHALE, 10_000_000_000_0000)
        .get()
        .unwrap();
    billing_events(chain);
    token
}

/// The whale reserves disk until the spot price is `times` what it is.
/// Returns (price before, price after), per MB.
fn raise(chain: &Chain, times: f64) -> (u64, u64) {
    let p = pricing(chain);
    let before = p.spot();
    // The price is k / Y^2: Y falls to Y / sqrt(times).
    let y = (p.remaining_capacity + p.max_capacity / p.curve_d) as f64;
    let take = (y - y / times.sqrt()) as u64;
    run(chain, vec![buy(WHALE, take)]);
    (before, pricing(chain).spot())
}

fn transfer(token: TID, from: AccountNumber, to: AccountNumber, amount: u64) -> Action {
    tokens::Wrapper::pack_from(from).transfer(
        token,
        Address::own(from),
        Address::own(to),
        amount.into(),
        "".into(),
        vec![],
        psibase::services::tokens::TransferFlags::NONE,
        psibase::services::tokens::Terms::NONE,
    )
}

// WHAT A SPECULATOR GETS, per token in. p0 is the price paid, p1 later.
//
// | Reserve, wait, give back                  | 0.9 at most, whatever p1 is |
// | Write rows, wait, remove them, give back  | 0.9 at most, whatever p1 is |
//
// Four accounts buy at p0: two reserve, two write rows. One of each sells
// after the price has risen 1.5 times, the other after 3 times.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn what_a_speculator_gets(chain: Chain) -> Result<(), psibase::Error> {
    let (carol, dave) = (account!("carol"), account!("dave"));
    let token = market(&chain, &[ALICE, BOB, carol, dave]);
    let n = 50_000u64;
    let value = (n - 156) as u32;
    assert_eq!(row(value), n);

    let p0 = pricing(&chain).spot();
    let mut reserve_in = Vec::new();
    let mut write_in = Vec::new();
    for (reserver, writer, id) in [(ALICE, BOB, 1u8), (carol, dave, 2)] {
        reserve_in.push(run(&chain, vec![buy(reserver, n)]).disk() as u64);
        write_in.push(run(&chain, vec![put(writer, id, value)]).disk() as u64);
    }

    for (i, (reserver, writer, id, times)) in [(ALICE, BOB, 1u8, 1.5f64), (carol, dave, 2, 2.0)]
        .into_iter()
        .enumerate()
    {
        raise(&chain, times);
        let rise = pricing(&chain).spot() as f64 / p0 as f64;
        println!("--- the price of disk is {rise:.3} times what it was ---");
        assert!((rise - [1.5, 3.0][i]).abs() < 0.05, "{rise}");

        // RESERVE, WAIT, GIVE BACK: nine tenths of what was paid, never
        // more, whatever the price is now.
        let gave = run(&chain, vec![sell(reserver, n)]);
        let out = (-gave.disk()) as u64;
        let released = curve(&gave.before.0).release_of(n);
        println!(
            "SPECULATOR reserve, wait, give back: in {}, out {out}: {:.4} per token in (the curve released {released}; {} went to the fee receiver)",
            reserve_in[i],
            out as f64 / reserve_in[i] as f64,
            released - out
        );
        assert_eq!(out, reserve_in[i] - reserve_in[i].div_ceil(10));
        assert!(
            released as f64 > rise * 0.95 * reserve_in[i] as f64,
            "the rise went to the fee receiver, not to the holder"
        );

        // WRITE ROWS, WAIT, REMOVE THEM, GIVE BACK: the rows come back at
        // what they cost, not at the price now, and sell for nine tenths
        // of that. No more than reserving gives.
        let freed = run(&chain, vec![remove(writer, id)]);
        let basis = freed.after.1.cost_basis;
        assert_eq!(
            basis, write_in[i],
            "freed bytes return at the account's own cost"
        );
        let gave = run(&chain, vec![sell(writer, n)]);
        let out = (-gave.disk()) as u64;
        println!(
            "SPECULATOR write rows, wait, remove, give back: in {}, out {out}: {:.4} per token in",
            write_in[i],
            out as f64 / write_in[i] as f64
        );
        assert_eq!(out, basis - basis.div_ceil(10));
        assert!(out * 10 <= write_in[i] * 9);
    }

    // And when the price FALLS the holder bears the fall: the whale gives
    // everything back; an account that reserved at the top gets what the
    // curve releases, which is less than nine tenths of what it paid.
    let top = run(&chain, vec![buy(ALICE, n)]);
    let whale = disk_of(&chain, WHALE).reserved;
    run(&chain, vec![sell(WHALE, whale)]);
    let gave = run(&chain, vec![sell(ALICE, n)]);
    let (paid, got) = (top.disk() as u64, (-gave.disk()) as u64);
    println!("SPECULATOR reserve at the top, give back after the fall: in {paid}, out {got}: {:.4} per token in", got as f64 / paid as f64);
    assert_eq!(got, curve(&gave.before.0).release_of(n));
    assert!(got * 10 < paid * 9);
    assert_eq!(
        gave.fees,
        gave.billed.net_cost + gave.billed.cpu_cost,
        "nothing was left over for the fee receiver"
    );
    sound("speculator", &chain, token);
    Ok(())
}

/// The hoarder's trade at one price rise. A hoarder stores two lots of
/// dummy rows while disk is cheap. After the rise, a buyer's transaction
/// has root action 1 = the hoarder's rows removed, root action 2 = a
/// payment to the hoarder, root action 3 = the buyer stores as much.
/// Once with a buyer that has paid for no disk, once with one that has
/// paid for as much as it buys.
fn hoarder(chain: &Chain, times: f64) {
    let (hoarder, fresh, settled) = (account!("hoarder"), account!("fresh"), account!("settled"));
    let token = market(chain, &[hoarder, fresh, settled]);
    for buyer in [fresh, settled] {
        // (Tokens to pay the hoarder with.)
        push_actions(chain, vec![transfer(token, ISSUER, buyer, 10_000_000_0000)]);
    }
    billing_events(chain);
    let n = row(40_000);
    let value = 40_000u32;

    // Cheap: the hoarder stores two lots; the settled buyer stores its
    // own data, as much as it will later buy.
    let lots = run(chain, vec![put(hoarder, 1, value), put(hoarder, 2, value)]);
    let lot_cost = lots.disk() as u64 / 2;
    run(chain, vec![put(settled, 3, value)]);

    let (p0, p1) = raise(chain, times);
    let rise = p1 as f64 / p0 as f64;
    // The payment the two agree: 80% of what the market asks for the lot now.
    let market_price = quote_cost(chain, fresh, n);
    let payment = market_price * 8 / 10;
    // (THE BUYER'S TRANSACTION ALSO STORES THE LOG ENTRY OF ITS PAYMENT in
    // the token service's history log, 316 billed bytes, which it buys at
    // the market like any byte it stores.)
    let entry = super::helpers::TRANSFER_LOG as u64;
    let entry_price = quote_cost(chain, fresh, n + entry) - market_price;
    println!("--- HOARDER at a price rise of x{rise:.3}: a lot of {n} bytes cost the hoarder {lot_cost}; the market now asks {market_price}; the buyer pays the hoarder {payment} ---");

    let balance = |who: AccountNumber| super::helpers::own_balance(chain, token, who);
    let hoarder_before = balance(hoarder);
    for (buyer, lot, id) in [(fresh, 1u8, 11u8), (settled, 2, 12)] {
        let had = per(chain, buyer);
        let hoarder_had = per(chain, hoarder);
        let ran = run(
            chain,
            vec![
                remove(buyer, lot),
                transfer(token, buyer, hoarder, payment),
                put(buyer, id, value),
            ],
        );
        let disk = ran.disk() as u64;
        let saving = market_price as i64 - disk as i64 - payment as i64;
        println!(
            "  buyer with {} bytes paid for: paid the market {disk} and the hoarder {payment}: against the market's {market_price} it {} {} tokens (smallest unit); its bytes paid for {} -> {}, reserved {}, accrued {}",
            had.0,
            if saving >= 0 { "saved" } else { "lost" },
            saving.abs(),
            had.0,
            per(chain, buyer).0,
            per(chain, buyer).2,
            per(chain, buyer).1,
        );
        let hoarder_now = per(chain, hoarder);
        println!(
            "    the hoarder: bytes paid for {} -> {}, accrued from the pool {} -> {}; pool {} bytes",
            hoarder_had.0, hoarder_now.0, hoarder_had.1, hoarder_now.1, pool(chain).bytes
        );
        if buyer == fresh {
            // P = 0: the hoarder's rows went to the pool, the buyer bought
            // from the market at the market's price. It gained nothing.
            assert_eq!(had.0, 0);
            assert!(
                disk.abs_diff(market_price + entry_price) <= 100,
                "{disk} paid to the market, which asked {market_price} and {entry_price} for the payment's log entry"
            );
            assert_eq!(
                saving,
                -(payment as i64) + (market_price as i64 - disk as i64)
            );
        } else {
            // P >= N: the removal was credited to the buyer and its own
            // write drew on that: nothing from the market.
            // (But the log entry of its payment, bought at the market.)
            assert!(had.0 >= n);
            assert!(
                disk > 0 && disk.abs_diff(entry_price) <= entry_price / 10 + 100,
                "{disk} paid to the market for an entry it asked {entry_price} for"
            );
            assert_eq!(
                per(chain, buyer).0,
                had.0 + entry,
                "N off its bytes paid for, N on again, and the entry"
            );
        }
    }
    // What the hoarder got for the two lots, and what its rows' removal
    // left it: its bytes paid for stand, the pool has accrued the first
    // lot to it (in its proportion), and the next transaction it pays for
    // makes that reserved disk at what the bytes cost the hoarder, worth
    // nine tenths of that given back.
    let paid_to_hoarder = balance(hoarder) - hoarder_before;
    transacts(chain, hoarder);
    let held = disk_of(chain, hoarder);
    let give_back = if held.reserved > 0 {
        super::disk::quote_give_back(chain, hoarder, held.reserved)
    } else {
        0
    };
    println!(
        "  HOARDER tokens in: {} (two lots); tokens out: {paid_to_hoarder} from the buyers, and {} reserved bytes from the pool that give back {give_back}: {:.3} per token in from the buyers alone, {:.3} with the give-back; it still has {} bytes paid for and no row",
        2 * lot_cost,
        held.reserved,
        paid_to_hoarder as f64 / (2 * lot_cost) as f64,
        (paid_to_hoarder + give_back) as f64 / (2 * lot_cost) as f64,
        held.paid,
    );
    assert_eq!(paid_to_hoarder, 2 * payment);
    sound("hoarder", chain, token);
}

// THE HOARDER AND THE BUYER, at a price rise of 1.5 and of 3: what
// remains of "holding disk paid" under VS-R36 and the pool. Printed for
// the record; the residual is VS-O37 (open).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_hoarder_and_the_buyer_at_one_and_a_half_times(chain: Chain) -> Result<(), psibase::Error> {
    hoarder(&chain, 1.5);
    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_hoarder_and_the_buyer_at_three_times(chain: Chain) -> Result<(), psibase::Error> {
    hoarder(&chain, 3.0);
    Ok(())
}

// VS-O35, OPEN, DEMONSTRATED AND NOT FIXED: a service that holds rows can
// let another's data replace them in place, which is no net change and
// costs nothing. The hoarder's service keeps a row; after the price has
// risen the buyer's data is written over it, the same size.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn vs_o35_a_row_replaced_in_place_is_disk_outside_the_market(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let (hoarder, buyer) = (account!("hoarder"), account!("fresh"));
    let token = market(&chain, &[hoarder, buyer]);
    let n = row(40_000);
    let stored = run(&chain, vec![put(hoarder, 1, 40_000)]);
    let cost = stored.disk() as u64;
    for times in [1.5f64, 3.0] {
        let (p0, p1) = raise(&chain, times / if times > 2.0 { 1.5 } else { 1.0 });
        let _ = (p0, p1);
        let rise = pricing(&chain).spot() as f64 / stored.before.0.spot() as f64;
        let market_price = quote_cost(&chain, buyer, n);
        // The buyer writes its data over the hoarder's row: in place.
        let ran = run(&chain, vec![put(buyer, 1, 40_000)]);
        println!(
            "VS-O35 at x{rise:.3}: the row cost the hoarder {cost}; the market asks {market_price} for {n} bytes; the buyer's data replaces the row in place: bytes added {}, removed {}, disk cost {}. Whatever the buyer pays the hoarder up to {market_price} is a gain to both; no rule on reservations sees it",
            ran.billed.disk_added, ran.billed.disk_removed, ran.disk()
        );
        assert_eq!(
            (ran.billed.disk_added, ran.billed.disk_removed, ran.disk()),
            (0, 0, 0)
        );
        assert_eq!(per(&chain, buyer), (0, 0, 0));
        assert_eq!(per(&chain, hoarder).0, n);
    }
    sound("VS-O35", &chain, token);
    Ok(())
}

/// A long random sequence: rows written, replaced and removed by whoever
/// happens to pay (so rows are often removed by an account that did not
/// pay for them), reserves and give-backs, several root actions to a
/// transaction, blocks passing. After each step:
///
/// * `sound` (VS-R29 and the pool's books): the service holds exactly its
///   credits, the curve's collateral and the fees owed; no payment
///   exceeded the collateral; reserved bytes and the pool add up; the sum
///   of bytes paid for is exact; the pool is never over-divided; every
///   byte stored is counted;
/// * VS-R21, with no condition on the price: NO ACCOUNT HAS TAKEN MORE
///   TOKENS OUT OF DISK THAN IT PUT IN.
///
/// With `moving`, the surge fee is off and a rich account reserves and
/// gives back gigabytes in between, so that the price of disk moves up
/// and down several times over; without it the surge fee is on.
fn random_sequence(chain: &Chain, moving: bool, steps: usize, seed: u64) {
    let who = [ALICE, BOB, account!("carol"), account!("dave")];
    let token = if moving {
        market(chain, &who)
    } else {
        let token = setup_with(chain, &who, 2_000_000_0000);
        set_params(
            chain,
            DiskParams {
                surge_target_rate: 2000,
                surge_blocks_avg: 3,
                surge_doubling_sec: 60,
                surge_halving_sec: 30,
                acct_window_blocks: 20,
                acct_allowance: 30_000,
                ..DiskParams::default()
            },
        );
        token
    };
    // THREE OF THE FOUR HAVE AN INVITER, and are refilled now and then,
    // which pays what they owe: Bob's inviter is Alice, whose balance
    // takes the payment; Carol's is an account that has not
    // accepted the token, paid into its escrow. (No random number is
    // drawn for any of this: the sequences are the ones they were.)
    let erin = account!("erin");
    super::commission::new_account(chain, token, erin);
    // (Dave's is Bob, whose own is Alice: his payments are divided.)
    for (account, inviter) in [(BOB, ALICE), (who[2], erin), (who[3], BOB)] {
        super::commission::invited(chain, token, account, inviter);
    }
    let alice_before = super::helpers::own_balance(chain, token, ALICE);
    let (mut accrued_most, mut paid_out) = (0u64, 0u64);
    let mut rng = StdRng::seed_from_u64(seed);
    let (mut deposited, mut redeemed) = (0u64, 0u64);
    let mut kinds = [0u32; 8];
    // What each account has paid for disk less what disk has paid it.
    let mut net_in = [0i64; 4];
    let mut least = [i64::MAX; 4];
    let (mut low, mut high) = (u64::MAX, 0u64);
    for step in 0..steps {
        if moving && step % 6 == 3 {
            // The whale moves the price: up by a half or more, or back down.
            let held = disk_of(chain, WHALE).reserved;
            if held > 0 && rng.random_range(0..3) == 0 {
                run(chain, vec![sell(WHALE, rng.random_range(held / 2..=held))]);
            } else if pricing(chain).remaining_capacity > pricing(chain).max_capacity / 2 {
                raise(chain, [1.3, 1.6, 2.2][rng.random_range(0..3)]);
            } else if held > 0 {
                run(chain, vec![sell(WHALE, held)]);
            }
        }
        let spot = pricing(chain).spot();
        (low, high) = (low.min(spot), high.max(spot));
        let index = rng.random_range(0..who.len());
        let payer = who[index];
        let mut actions = Vec::new();
        for _ in 0..rng.random_range(1..4) {
            let id = rng.random_range(0..10u8);
            let value = [0u32, 300, 2000, 9000, 30_000][rng.random_range(0..5)];
            let kind = rng.random_range(0..8);
            kinds[kind] += 1;
            actions.push(match kind {
                0 | 1 => put(payer, id, value),
                2 | 3 => remove(payer, id),
                4 => Storage::pack_from(payer).swap(id, rng.random_range(0..10u8), 20, value),
                5 => Storage::pack_from(payer).flash(id + 20, 20, value),
                6 => buy(payer, rng.random_range(1..20_000u64)),
                _ => {
                    let held = disk_of(chain, payer).reserved;
                    if held == 0 {
                        remove(payer, id)
                    } else {
                        sell(payer, rng.random_range(1..=held))
                    }
                }
            });
        }
        // Every fifth step fuel is bought for the payer and its
        // transaction asks for a refill, which pays its inviter.
        if step % 5 == 2 {
            buy_fuel(chain, token, ISSUER, payer, 1_0000).get().unwrap();
            actions.push(Wrapper::pack_from(payer).refresh_res());
        }
        let owed_before = super::commission::due(chain, payer);
        accrued_most = accrued_most.max(owed_before);
        let before_pool = pool(chain);
        let collateral = pricing(chain).collateral;
        let ran = try_run(chain, actions);
        if step % 5 == 2 && ran.trace.error.is_none() {
            paid_out += owed_before;
        }
        if let Some(error) = ran.trace.error_text() {
            // (A give-back of more than is reserved after an earlier
            // action of the same transaction used it: refused whole.)
            assert!(
                error.contains("more than the account has reserved")
                    || error.contains("insufficient resource balance"),
                "step {step}: {error}"
            );
        } else {
            // No payment exceeded what the curve held.
            assert!(
                ran.disk() >= 0 || (-ran.disk()) as u64 <= collateral,
                "step {step}"
            );
            net_in[index] += ran.disk();
            least[index] = least[index].min(net_in[index]);
            assert!(
                net_in[index] >= 0,
                "step {step}: {payer} has taken {} more tokens out of disk than it put in",
                -net_in[index]
            );
        }
        let after_pool = pool(chain);
        if after_pool.bytes > before_pool.bytes {
            deposited += after_pool.bytes - before_pool.bytes;
        } else {
            redeemed += before_pool.bytes - after_pool.bytes;
        }
        sound(&format!("step {step}"), chain, token);
        if step % 7 == 0 {
            for _ in 0..rng.random_range(0..6) {
                chain.start_block();
                chain.finish_block();
            }
        }
    }
    // Everybody transacts and gives back all it has reserved: the most
    // tokens any of them can take out.
    for (index, account) in who.iter().enumerate() {
        transacts(chain, *account);
        let held = disk_of(chain, *account).reserved;
        if held > 0 {
            net_in[index] += run(chain, vec![sell(*account, held)]).disk();
        }
        assert!(
            net_in[index] >= 0,
            "{account} has taken {} more out than it put in",
            -net_in[index]
        );
    }
    sound("the end", chain, token);
    // What was paid to inviters went where it was sent: the half in
    // tokens to Alice's balance (she sends none of her balance away in
    // the sequence), or to the escrow held for Erin; nothing waits.
    let erin_holds = super::helpers::escrow_balance(
        chain,
        token,
        psibase::services::virtual_server::commission_address(erin),
    );
    let alice_got = super::helpers::own_balance(chain, token, ALICE) - alice_before;
    println!(
        "  commission: {paid_out} paid at refills (the most due from one account at a time: {accrued_most}); the halves in tokens: {alice_got} to an inviter's balance, {erin_holds} to an inviter's escrow"
    );
    assert!(
        accrued_most > 0 && alice_got > 0 && erin_holds > 0,
        "the sequence paid commission both ways"
    );
    let the_pool = pool(chain);
    let p = pricing(chain);
    // (All accounts: the producer, who set the parameters with a proposal
    // and has not transacted since, has bytes paid for too, and what
    // accrues to it sits in the pool until it transacts: VS-O38.)
    let everyone: Vec<crate::tables::tables::DiskAccountRow> =
        (&chain.open::<_, DiskAccountTable>().get_index_pk())
            .into_iter()
            .collect();
    let accrued: u64 = everyone.iter().map(|a| a.accrued_at(&the_pool)).sum();
    let idle: u64 = everyone
        .iter()
        .filter(|a| !who.contains(&a.account))
        .map(|a| a.accrued_at(&the_pool))
        .sum();
    println!("  accrued to accounts that did not transact again (VS-O38): {idle} bytes");
    println!(
        "RANDOM SEQUENCE of {steps} transactions (seed {seed}; actions by kind {kinds:?}); the spot price ranged from {low} to {high} per MB ({:.2} times): pool net deposited {deposited}, net redeemed {redeemed}; at the end the pool holds {} bytes: {accrued} accrued to accounts, {} dust (rounding, no account's); sum of bytes paid for {}; collateral {}; reserved by accounts {}; stored {}, of them unpaid {}",
        high as f64 / low as f64,
        the_pool.bytes,
        the_pool.bytes - accrued,
        the_pool.sum_paid,
        p.collateral,
        p.reserved - the_pool.bytes,
        p.used(),
        p.unpaid,
    );
    for (index, account) in who.iter().enumerate() {
        println!(
            "  {account}: (P, E, R) = {:?}, cost in use {}; tokens put into disk less tokens taken out: {} at the end, never under {}",
            per(chain, *account),
            disk_of(chain, *account).cost_in_use,
            net_in[index],
            least[index]
        );
    }
    assert!(
        deposited > 0 && redeemed > 0,
        "the sequence exercised the pool"
    );
    if moving {
        assert!(high as f64 / low as f64 > 3.0, "the price moved");
    }
}

// VS-R29 AND THE POOL'S BOOKS after every step, with the surge fee on.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_books_balance_after_every_step_of_a_long_random_sequence(
    chain: Chain,
) -> Result<(), psibase::Error> {
    random_sequence(&chain, false, 200, 2445);
    Ok(())
}

// VS-R21, WITHOUT A CONDITION ON THE PRICE: over a long random sequence
// of reserves, uses, frees and give-backs by several accounts, with the
// price moving several times over, no account ever takes more tokens out
// of disk than it put in. (And the books balance at every step.)
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn no_account_takes_more_out_of_disk_than_it_put_in(chain: Chain) -> Result<(), psibase::Error> {
    random_sequence(&chain, true, 200, 21);
    Ok(())
}

// ---------------------------------------------------------------------
// What a transaction pays in overhead
// ---------------------------------------------------------------------

/// The rows of this service's tables, by table: for counting which were
/// written by a transaction.
fn own_rows(chain: &Chain) -> Vec<(&'static str, Vec<u8>, Vec<u8>)> {
    fn prefix<T: Table<R>, R: psibase::TableRecord>() -> Vec<u8> {
        psio::to_key(&(T::SERVICE, T::TABLE_INDEX))
    }
    let tables: Vec<(&'static str, Vec<u8>)> = vec![
        ("capacity pricing", prefix::<CapacityPricingTable, _>()),
        ("fuel of a reserve", prefix::<CreditTable, _>()),
        ("fees owed", prefix::<FeesOwedTable, _>()),
        ("account", prefix::<DiskAccountTable, _>()),
        ("index points", prefix::<IndexPointsTable, _>()),
    ];
    chain.select_chain();
    let mut out = Vec::new();
    for (name, prefix) in tables {
        // The handle is the table: its end is the table's end.
        let handle = psibase::KvHandle::new(DbId::Service, &prefix, psibase::KvMode::Read);
        let mut from = Vec::new();
        while let Some((key, value)) = psibase::kv_first(&handle, &from, &[]) {
            from = key.clone();
            from.push(0);
            out.push((name, [prefix.as_slice(), key.as_slice()].concat(), value));
        }
    }
    out
}

struct Measured {
    written: Vec<&'static str>,
    /// What the first one's record came to on the system's account: its
    /// row in transact's table less the expired rows it removed.
    record: i64,
    cpu_ns: Vec<u64>,
    disk_cost: i64,
}

/// Runs `make()` `times` times (each a transaction of one payer), and
/// says which of this service's rows the first one wrote and how long
/// each ran.
fn measure(chain: &Chain, times: usize, mut make: impl FnMut(usize) -> Vec<Action>) -> Measured {
    let mut measured = Measured {
        written: vec![],
        record: 0,
        cpu_ns: vec![],
        disk_cost: 0,
    };
    for i in 0..times {
        let actions = make(i);
        // THE SECOND TRANSACTION OF ITS BLOCK. The first billed
        // transaction of a block brings the service's figures up to the
        // block and writes them (the curve's row, which holds the surge
        // figures, among them), and is told what the block's start
        // stored: neither is the measured transaction's own. So bob
        // transacts first.
        chain.start_block();
        let first = push_actions(chain, vec![Wrapper::pack_from(BOB).conf_buffer(None)]);
        assert!(first.error.is_none(), "{:?}", first.error_text());
        let before = own_rows(chain);
        let records = super::helpers::records(chain);
        let ran = super::disk::try_run_in_block(chain, actions);
        assert!(ran.trace.error.is_none(), "{:?}", ran.trace.error_text());
        if i == 0 {
            // (Read after the transaction and before the block ends.)
            measured.disk_cost = ran.disk();
            measured.record = records.net_of_one(chain);
        }
        let after = own_rows(chain);
        if i == 0 {
            for (name, key, value) in &after {
                if before.iter().find(|(_, k, _)| k == key).map(|(_, _, v)| v) != Some(value) {
                    measured.written.push(*name);
                }
            }
        }
        measured.cpu_ns.push(ran.billed.cpu_ns);
    }
    measured
}

fn median(values: &[u64]) -> u64 {
    let mut sorted = values.to_vec();
    sorted.sort();
    sorted[sorted.len() / 2]
}

// THE OVERHEAD TABLE, MEASURED. Rows written are found by comparing this
// service's rows before and after (the first billed transaction of a
// block writes the surge figures and the open bars, so the measured one
// is the second of its block: `measure`). Rows read are by construction,
// said in the table printed. The time is the whole transaction's as it was billed,
// on this machine, in the tester: the median of the runs; what disk adds
// is the difference from the plain transfer.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn what_a_transaction_pays_in_overhead(chain: Chain) -> Result<(), psibase::Error> {
    let (plain, holder, reserver, market_user, freer, other, accruer) = (
        account!("plain"),
        account!("holder"),
        account!("reserver"),
        account!("marketer"),
        account!("freer"),
        account!("other"),
        account!("accruer"),
    );
    let all = [
        ALICE,
        BOB,
        plain,
        holder,
        reserver,
        market_user,
        freer,
        other,
        accruer,
    ];
    let token = setup_with(&chain, &all, 200_000_0000);
    for who in [plain, holder, accruer] {
        push_actions(&chain, vec![transfer(token, ISSUER, who, 1000_0000)]);
    }
    billing_events(&chain);
    const RUNS: usize = 25;

    // 0. A transfer between two existing balances, by a payer with no
    //    disk account row: no net storage.
    send(&chain, token, plain, BOB, 1).get()?;
    let t_plain = measure(&chain, RUNS, |_| vec![transfer(token, plain, BOB, 1)]);
    // 0b. The same by a payer that has bytes paid for and nothing accrued.
    run(&chain, vec![put(holder, 1, 600)]);
    send(&chain, token, holder, BOB, 1).get()?;
    let t_holder = measure(&chain, RUNS, |_| vec![transfer(token, holder, BOB, 1)]);
    // (For comparison: writing a row in place, no net.)
    let t_in_place = measure(&chain, RUNS, |_| vec![put(holder, 1, 600)]);
    // 0c. The same by a payer with bytes accrued from the pool: redeemed
    //     at its start. (Each run: another account removes a row it paid for.)
    send(&chain, token, accruer, BOB, 1).get()?;
    let t_accrued = measure(&chain, 8, |i| {
        run(&chain, vec![put(accruer, 100 + i as u8, 600)]);
        run(&chain, vec![remove(other, 100 + i as u8)]);
        vec![transfer(token, accruer, BOB, 1)]
    });
    // 1. A new row, covered by the payer's reservation.
    run(&chain, vec![buy(reserver, 100_000)]);
    let t_reserved = measure(&chain, RUNS, |i| vec![put(reserver, 30 + i as u8, 600)]);
    // 2. The same, with no reservation: from the market.
    run(&chain, vec![put(market_user, 60, 600)]);
    let t_market = measure(&chain, RUNS, |i| vec![put(market_user, 61 + i as u8, 600)]);
    // 3. A transaction that frees a row its payer paid for.
    for i in 0..RUNS {
        run(&chain, vec![put(freer, 130 + i as u8, 600)]);
    }
    let t_free = measure(&chain, RUNS, |i| vec![remove(freer, 130 + i as u8)]);
    // 4. A transaction that frees a row its payer did not pay for.
    for i in 0..RUNS {
        run(&chain, vec![put(freer, 170 + i as u8, 600)]);
    }
    let t_other = measure(&chain, RUNS, |i| vec![remove(other, 170 + i as u8)]);
    let base = median(&t_plain.cpu_ns) as i64;
    println!("OVERHEAD, measured (psitest on this machine; {RUNS} runs each, the median; a transaction's whole time as billed)");
    println!("| Transaction | Disk rows read (by construction) | Rows of the service written | Disk cost | Time, ns | Against the plain transfer |");
    println!("|---|---|---|---|---|---|");
    let line = |name: &str, reads: &str, m: &Measured| {
        println!(
            "| {name} | {reads} | {} | {} | {} | {:+} |",
            m.written.join(", "),
            m.disk_cost,
            median(&m.cpu_ns),
            median(&m.cpu_ns) as i64 - base
        );
    };
    line(
        "A transfer between two existing balances; the payer has no bytes paid for",
        "start: account. Settlement: capacity pricing",
        &t_plain,
    );
    line(
        "The same; the payer has bytes paid for, nothing accrued",
        "start: account, capacity pricing. Settlement: capacity pricing",
        &t_holder,
    );
    line(
        "The same; the payer has bytes accrued: redeemed at its start",
        "start: account, capacity pricing. Settlement: capacity pricing",
        &t_accrued,
    );
    line(
        "A row replaced in place: no net",
        "start: account, capacity pricing. Settlement: capacity pricing",
        &t_in_place,
    );
    line(
        "A new row, covered by the payer's reservation",
        "start: account, capacity pricing. Settlement: capacity pricing",
        &t_reserved,
    );
    line(
        "A new row, from the market",
        "start: account, capacity pricing. Settlement: capacity pricing",
        &t_market,
    );
    line(
        "Frees a row its payer paid for",
        "start: account, capacity pricing. Settlement: capacity pricing",
        &t_free,
    );
    line(
        "Frees a row its payer did not pay for",
        "start: account. Settlement: capacity pricing",
        &t_other,
    );

    // What must hold whatever the machine: which rows are written. EVERY
    // billed transaction writes the fees owed and the payer's one row,
    // which holds its fuel and its disk, as it did before disk
    // reservations; and the curve's, for the bytes that move it. A
    // transaction that moves no bytes of its own moves the curve by the
    // system's: the record of the transaction, which is its row in
    // transact's table less the expired rows it removed
    // (gofractally/psibase#2512). With exactly one removed that is
    // nothing, and the curve's row is not written; `record` says which it
    // was. DISK ADDS NO ROW: the pool and the surge figures are in the
    // curve's row.
    const EVERY: [&str; 3] = ["capacity pricing", "fees owed", "account"];
    const NO_NET: [&str; 2] = ["fees owed", "account"];
    for (name, measured) in [
        ("plain", &t_plain),
        ("holder", &t_holder),
        ("in place", &t_in_place),
        ("accrued", &t_accrued),
        ("reserved", &t_reserved),
        ("market", &t_market),
        ("free", &t_free),
        ("other", &t_other),
    ] {
        // (Those that move nothing of their own in the curve's row. Not
        // "accrued", whose redeemed bytes come out of the pool, nor
        // "reserved", whose new row is bytes in use: both are figures of
        // that row.)
        let no_net_of_its_own = ["plain", "holder", "in place"].contains(&name);
        println!(
            "OVERHEAD {name}: its record came to {}, rows written {:?}",
            measured.record, measured.written
        );
        if no_net_of_its_own && measured.record == 0 {
            assert_eq!(measured.written, NO_NET, "{name}");
        } else {
            assert_eq!(
                measured.written, EVERY,
                "{name}: its record came to {}",
                measured.record
            );
        }
    }
    // (A TRANSFER BUYS THE BYTES OF ITS OWN LOG ENTRY in the token
    // service's history log, 316 billed bytes, at the market: the two
    // that are transfers pay for disk, and so have the capacity curve's
    // row written with the two rows every transaction writes. The others
    // pay nothing for disk.)
    assert!(
        t_plain.disk_cost > 0 && t_holder.disk_cost > 0,
        "{} {}",
        t_plain.disk_cost,
        t_holder.disk_cost
    );
    assert_eq!(
        (t_reserved.disk_cost, t_free.disk_cost, t_other.disk_cost),
        (0, 0, 0)
    );
    assert!(t_market.disk_cost > 0);
    let _ = (
        surge(&chain),
        ask::<DiskParams>(&chain, Wrapper::pack_from(ALICE).get_disk_params()),
        give_back_split(0, 0, 0),
    );
    sound("overhead", &chain, token);
    Ok(())
}
