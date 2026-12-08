//! THE MANIPULATION CASE of the design book ("What keeps the index
//! honest"), against the real `vserver`: an account holds the claim that
//! gains when disk gets dearer (LONG), then reserves real disk to raise
//! the spot price, holds it for the index's window, is paid at the
//! settlement, and gives the disk back. The test prints what the claim
//! gained and what the reservation cost, with the surge fee off (the
//! curve and the give-back fee alone) and on.
//!
//! What is asserted is what the design promises whatever the numbers: a
//! reservation gives back no more than nine tenths of what it cost, and
//! the claim gains no more than the cap allows. Whether the attack pays
//! depends on how much LONG can be held against the cost of moving the
//! curve: with the surge fee off and a position large enough it does
//! (the third case prints one), which is the open point of the design
//! ("whether open interest is capped against the cost of moving the
//! curve"); no cap is built in this stage.

#![allow(non_snake_case)]

use crate::tables::*;
use crate::{funds_of, Wrapper, FUNDS_TERMS, MARKET};
use disk_market_core::UNIT;
use psibase::services::token_types::{Precision, Quantity};
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::services::virtual_server::{fuel_address, DiskAccount, DiskIndex, DiskParams, Wrapper as VServer};
use psibase::tester::PRODUCER_ACCOUNT;
use psibase::*;

const ISSUER: AccountNumber = account!("mint");
const FEES: AccountNumber = account!("fees");
/// Funds the pool.
const LP: AccountNumber = account!("funder");
/// Holds LONG and moves the price.
const MALLORY: AccountNumber = account!("mallory");
/// The index's window, and the market's period, in the test.
const WINDOW: u32 = 32;
const PERIOD: u32 = 80;

fn rpc<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(chain: &Chain, action: Action) -> T {
    let trace = chain.run_action(RunMode::RPC, false, action);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    psio::from_pssz(&trace.action_traces[0].raw_retval).unwrap()
}

fn index(chain: &Chain) -> DiskIndex {
    rpc(chain, VServer::pack_from(LP).get_disk_index())
}

/// An account's fuel: what disk is paid from and a give-back is paid into.
fn fuel(chain: &Chain, account: AccountNumber) -> u64 {
    rpc::<Quantity>(chain, VServer::pack_from(account).get_resources(account)).value
}

fn send(chain: &Chain, token: u32, from: AccountNumber, to: Address, amount: u64, terms: u8) {
    Tokens::push_from(chain, from).transfer(token, Address::own(from), to, amount.into(), "".into(), vec![], 0, terms).get().unwrap();
}

/// A chain that bills in a token of its own, with the index's window at
/// 32 blocks and, where `surge` is false, the surge fee off.
fn billing(chain: &Chain, surge: bool) -> u32 {
    for account in [ISSUER, FEES, LP, MALLORY] {
        chain.new_account(account).unwrap();
    }
    let supply: u64 = 21_000_000_000_0000;
    let t = Tokens::push_from(chain, ISSUER);
    let token = t.create(Precision::new(4).unwrap(), supply.into()).get().unwrap();
    t.mint(token, supply.into(), "".into()).get().unwrap();
    for setting in [0u8, 1, 2] {
        t.setTokenConf(token, setting, true).get().unwrap();
    }
    for account in [FEES, LP, MALLORY, PRODUCER_ACCOUNT] {
        let a = Tokens::push_from(chain, account);
        a.accept(token).get().unwrap();
        a.setState(token, 1).get().unwrap();
    }
    send(chain, token, ISSUER, Address::own(PRODUCER_ACCOUNT), 300_000_0000, 0);
    chain.finish_block();
    VServer::push(chain).init().get().unwrap();
    chain.finish_block();
    chain.propose::<VServer>(PRODUCER_ACCOUNT, VServer::SERVICE).init_billing(FEES, token).get().unwrap();
    send(chain, token, PRODUCER_ACCOUNT, fuel_address(PRODUCER_ACCOUNT, None), 100_000_0000, 0);
    chain.propose::<VServer>(PRODUCER_ACCOUNT, VServer::SERVICE).enable_billing().get().unwrap();
    // Fuel: the producer for the issuer, the issuer (who holds the
    // supply) for everybody who sends a transaction.
    send(chain, token, PRODUCER_ACCOUNT, fuel_address(ISSUER, None), 1_000_0000, 0);
    for (account, amount) in [(LP, 10_000_0000u64), (MARKET, 1_000_0000), (FEES, 1_000_0000), (MALLORY, 5_000_000_000_0000)] {
        send(chain, token, ISSUER, fuel_address(account, None), amount, 0);
    }
    let params: DiskParams = rpc(chain, VServer::pack_from(LP).get_disk_params());
    let params = if surge { params } else { DiskParams { surge_target_rate: 1 << 50, acct_factor_ppm: 0, ..params } };
    chain.propose::<VServer>(PRODUCER_ACCOUNT, VServer::SERVICE).set_disk_params(DiskParams { index_window_blocks: WINDOW, ..params }).get().unwrap();
    // Their balances, to deposit at the market.
    send(chain, token, ISSUER, Address::own(LP), 8_000_000_000_0000, 0);
    send(chain, token, ISSUER, Address::own(MALLORY), 1_000_000_000_0000, 0);
    token
}

struct Outcome {
    /// Tokens: what the LONG cost, what it came back as.
    long_cost: u64,
    long_back: u64,
    /// The most the LONG could have gained: to the cap.
    long_bound: u64,
    /// What the reservation cost and what giving it back paid.
    disk_paid: u64,
    disk_back: u64,
}

/// `pool_mb`: the LONG the pool starts with, in MB. `hold_mb`: the LONG
/// Mallory buys. `times`: how far she raises the spot price.
fn attack(chain: &Chain, surge: bool, pool_mb: u64, hold_mb: u64, times: u64) -> Outcome {
    let token = billing(chain, surge);
    Wrapper::push_from(chain, MARKET).set_params(Params { period_blocks: PERIOD, ..Params::default() }).get().unwrap();
    // The index is the real one: let it settle over a window first.
    for _ in 0..WINDOW + 2 {
        chain.start_block();
    }
    let before = index(chain);
    assert!(before.index > 0, "vserver reports no price of disk: {before:?}");
    Wrapper::push_from(chain, LP).start().get().unwrap();
    let period: Period = chain.open::<_, PeriodTable>().get_index_pk().get(&()).unwrap();
    assert_eq!((period.token, period.k), (token, 4 * before.index));

    // The pool: `pool_mb` of LONG at the index, so (cap + index) a MB.
    let funding = pool_mb * 5 * before.index;
    send(chain, token, LP, funds_of(LP), funding, FUNDS_TERMS);
    Wrapper::push_from(chain, LP).fund(funding, 0).get().unwrap();
    let market = |chain: &Chain| chain.open::<_, MarketTable>().get_index_pk().get(&()).unwrap();
    let price_before = market(chain).pool_tokens as u128 * UNIT as u128 / market(chain).pool_long as u128;

    // Mallory buys LONG.
    send(chain, token, MALLORY, funds_of(MALLORY), 500_000_000_0000, FUNDS_TERMS);
    let long_cost = Wrapper::push_from(chain, MALLORY).buy_long(hold_mb * UNIT, u64::MAX).get().unwrap();
    let long_bound = hold_mb * period.k - long_cost;

    // She reserves real disk until the spot price is `times` what it was.
    let fuel_before = fuel(chain, MALLORY);
    let mut chunk: u64 = 1 << 30;
    let mut reserved: u64 = 0;
    while index(chain).spot < times * before.spot && chunk >= 1 << 20 {
        match VServer::push_from(chain, MALLORY).buy_disk(chunk).get() {
            Ok(()) => reserved += chunk,
            Err(_) => chunk /= 2,
        }
    }
    let disk_paid = fuel_before - fuel(chain, MALLORY);
    let raised = index(chain);
    // She holds it for the index's window and to the end of the period.
    while {
        let (block, _) = block_of(chain);
        block <= period.end_block
    } {
        chain.start_block();
    }
    let at_end = index(chain);

    // The settlement; her LONG is paid, and she sells what she still holds.
    let funds_before = funds(chain, token);
    Wrapper::push_from(chain, MALLORY).roll(MALLORY).get().unwrap();
    let settlement: Settlement = chain.open::<_, SettlementTable>().get_index_pk().get(&1).unwrap();
    let held = chain.open::<_, PositionTable>().get_index_pk().get(&MALLORY).map_or(0, |p| p.long);
    if held > 0 {
        Wrapper::push_from(chain, MALLORY).sell_long(held, 0).get().unwrap();
    }
    let long_back = funds(chain, token) - funds_before;

    // She gives the disk back.
    let account: DiskAccount = rpc(chain, VServer::pack_from(MALLORY).get_disk_account(MALLORY));
    let fuel_before = fuel(chain, MALLORY);
    VServer::push_from(chain, MALLORY).sell_disk(account.reserved).get().unwrap();
    let disk_back = fuel(chain, MALLORY) - fuel_before;
    let after = index(chain);

    let t = |units: u64| format!("{}.{:04}", units / 10_000, units % 10_000);
    let signed = |a: u64, b: u64| if a >= b { format!("+{}", t(a - b)) } else { format!("-{}", t(b - a)) };
    println!("MANIPULATION, the surge fee {}: a pool of {pool_mb} MB of LONG, {hold_mb} MB bought, the spot price raised {times} times", if surge { "ON (default parameters)" } else { "OFF" });
    println!("  price of disk a MB: index {} and spot {} before; spot {} after reserving {} MB; index {} at the period's end; spot {} after giving back", t(before.index), t(before.spot), t(raised.spot), reserved / 1_000_000, t(at_end.index), t(after.spot));
    println!("  the claim: cap {} a MB; pool price {} before; bought for {} ({} a MB); settled at index {} (worth to the cap: {} a MB)", t(period.k), t(price_before as u64), t(long_cost), t(long_cost / hold_mb), t(settlement.index), t(settlement.index.min(settlement.k)));
    println!("  the claim came back as {}: {} (the most the cap allows: +{})", t(long_back), signed(long_back, long_cost), t(long_bound));
    println!("  the reservation: paid {}, given back {}: {} ({}% of what was paid is lost)", t(disk_paid), t(disk_back), signed(disk_back, disk_paid), (disk_paid - disk_back) as u128 * 100 / disk_paid as u128);
    let (gain, cost) = (long_back as i128 - long_cost as i128, disk_paid as i128 - disk_back as i128);
    let ratio = if gain > 0 { format!("The reservation cost {:.1} tokens for each token the claim gained.", cost as f64 / gain as f64) } else { "The claim gained nothing.".to_string() };
    println!("  NET: {} tokens ({}). {ratio}", (gain - cost) / 10_000, if gain > cost { "THE ATTACK PAID" } else { "the attack lost" });
    Outcome { long_cost, long_back, long_bound, disk_paid, disk_back }
}

fn block_of(chain: &Chain) -> (u32, u32) {
    let header: BlockHeader = rpc(chain, psibase::services::transact::Wrapper::pack_from(LP).currentBlock());
    (header.blockNum, 0)
}

/// Mallory's funds at the market.
fn funds(chain: &Chain, token: u32) -> u64 {
    rpc::<psibase::services::tokens::Escrow>(chain, Tokens::pack_from(MALLORY).getEscrow(token, funds_of(MALLORY))).amount.value
}

fn promised(o: &Outcome) {
    // A reservation gives back no more than nine tenths of what it cost
    // (a few tokens of transaction fees are in the fuel as well).
    assert!(o.disk_back as u128 * 10 <= o.disk_paid as u128 * 9 + 10 * 10_000, "{} of {}", o.disk_back, o.disk_paid);
    // The claim gains no more than the cap allows.
    assert!(o.long_back <= o.long_cost + o.long_bound);
}

#[psibase::test_case(packages("DiskMarket", "VirtualServer", "StagedTx"))]
fn holding_long_and_reserving_disk_with_the_surge_fee_off(chain: Chain) -> Result<(), psibase::Error> {
    let o = attack(&chain, false, 1_000, 100, 2);
    promised(&o);
    Ok(())
}

#[psibase::test_case(packages("DiskMarket", "VirtualServer", "StagedTx"))]
fn holding_long_and_reserving_disk_with_the_surge_fee_on(chain: Chain) -> Result<(), psibase::Error> {
    let o = attack(&chain, true, 1_000, 100, 2);
    promised(&o);
    Ok(())
}

/// With the surge fee off, the reservation loses its tenth and no more,
/// whatever the claim is worth: a position large enough gains more than
/// that. Printed, not judged: there is no cap on open interest in this
/// stage.
#[psibase::test_case(packages("DiskMarket", "VirtualServer", "StagedTx"))]
fn holding_a_large_long_and_reserving_disk_with_the_surge_fee_off(chain: Chain) -> Result<(), psibase::Error> {
    let o = attack(&chain, false, 20_000, 2_000, 2);
    promised(&o);
    Ok(())
}
