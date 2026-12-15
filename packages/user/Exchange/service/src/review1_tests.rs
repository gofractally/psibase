//! The first review of the tokens port (REVIEW-1), pinned on a chain.
//!
//! Each test here ASSERTS WHAT HAPPENS TODAY. Where today's behaviour is a
//! fault that the owner has still to decide the fix of, the test says so:
//! it is there so that the fault cannot be forgotten and so that the fix,
//! whichever it is, has to change the test.
use super::*;

fn refused_with<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    result: &psibase::ChainResult<T>,
    words: &str,
) -> bool {
    result
        .trace
        .error
        .as_deref()
        .is_some_and(|e| String::from_utf8_lossy(e).contains(words))
}
fn pool_at(chain: &Chain, market: u64, bid: bool, price: u64) -> Pool {
    let row = chain
        .open::<_, BookTable>()
        .get_index_pk()
        .get(&(
            market,
            bid,
            if bid {
                crate::math::MAX_PRICE - price
            } else {
                price
            },
        ))
        .expect("a level at this price");
    chain
        .open::<_, PoolTable>()
        .get_index_pk()
        .get(&row.generation)
        .unwrap()
}
fn market_row(chain: &Chain, market: u64) -> Market {
    chain
        .open::<_, MarketTable>()
        .get_index_pk()
        .get(&market)
        .unwrap()
}

// ---------------------------------------------------------------- item 1

/// REVIEW-1 item 1 was: one unit recalled from a book's row refused every
/// exit that pays both tokens, for good, and so locked the OTHER token of
/// every such order and stop. It is ended by the recourse rule
/// (`ledger.rs`; `DESIGN-TOKENS.md` 5), whose tests are
/// `token_safety_tests.rs`. Pinned here in the review's own case: one unit
/// taken, a partly filled bid.
#[psibase::test_case(packages("Exchange"))]
fn review1_item1_one_unit_taken_from_a_book_no_longer_locks_the_other_token(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup_tokens(&chain, false, false)?;
    let (alice, trader) = (account!("alice"), account!("trader"));
    Wrapper::push_from(&chain, alice)
        .limit(f.market, true, 99, 50 * 99 * 100)
        .get()?;
    Wrapper::push_from(&chain, trader)
        .trade(f.market, true, 7_000, 0, 64)
        .get()?;
    let level = pool_at(&chain, f.market, true, 99);
    assert!(
        level.incoming > 0 && level.outgoing > 0 && level.active,
        "a partly filled bid: {level:?}"
    );
    recall(&chain, f.base, book_of(f.market), 1)?;
    let deficits = [(f.market, f.base, 1)];
    // Nothing new enters the market.
    let t = Wrapper::push_from(&chain, trader);
    assert!(refused_with(
        &t.trade(f.market, true, 1_000, 0, 16),
        crate::ledger::PAUSED
    ));
    assert!(refused_with(
        &t.limit(f.market, false, 110, 100),
        crate::ledger::PAUSED
    ));
    // Her exit: all of her quote; of her base, all but at most the unit.
    let (quote_before, base_before) = (held(&chain, alice, f.quote), held(&chain, alice, f.base));
    let (refund, earned) = Wrapper::push_from(&chain, alice)
        .cancel(f.market, true, 99)
        .get()?;
    assert_eq!(refund, level.outgoing);
    assert_eq!(held(&chain, alice, f.quote), quote_before + refund);
    let paid = held(&chain, alice, f.base) - base_before;
    assert!(earned - paid <= 1, "{paid} of {earned}");
    assert_eq!(owed(&chain, alice, f.market, f.base), (0, earned - paid));
    audit_with_deficits(&chain, &deficits);
    Ok(())
}

// ---------------------------------------------------------------- item 3

/// REVIEW-1 item 3, AS IT IS TODAY (real; a fix is proposed, not built).
///
/// A lending vault's sole lender holds ONE share. A loan whose face unit
/// is 2 pays a fee of 1 a unit, half of it, into the vault; borrowing and
/// repaying its own loans the lender doubles the vault each time, at no
/// cost to itself (it owns the whole vault). After 14 cycles the one share
/// is worth 16,384. The next lender's deposit then buys
/// `deposit / 16,384` shares rounded DOWN:
/// - 32,767 buys one share, worth (16,384 + 32,767) / 2 = 24,575: the
///   second lender has lost 8,192, a quarter of the deposit, to the first;
/// - anything below 16,384 buys none and is refused: the vault is closed
///   to small lenders.
/// Every step passes the market's `check`.
#[psibase::test_case(packages("Exchange"))]
fn review1_item3_a_sole_lender_inflates_its_share_and_takes_a_quarter_of_the_next_deposit(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (alice, bob, lp) = (account!("alice"), account!("bob"), account!("lp"));
    // A margin market whose price step is one unit of quote: a long loan at
    // price 2 has a face of 2 a unit (and 200 of base as collateral).
    let market = Wrapper::push_from(&chain, lp)
        .create(f.base, f.quote, 1_000_000, 100_000_000, 100, 1)
        .get()?;
    let a = Wrapper::push_from(&chain, alice);
    let before = (held(&chain, alice, f.base), held(&chain, alice, f.quote));
    assert_eq!(
        a.lend(market, false, 1).get()?,
        1,
        "the first lender: one unit, one share"
    );
    let mut vault = 1_u64;
    for cycle in 0..14 {
        // Borrow all the vault's cash: `vault` units, each advancing 2 - 1.
        assert_eq!(
            a.borrow(market, true, 2, vault).get()?,
            vault,
            "cycle {cycle}"
        );
        assert_eq!(a.repay(market, true, 2, vault).get()?, vault * 200);
        vault *= 2;
        let m = market_row(&chain, market);
        assert_eq!(
            (m.vault_quote, m.debt_quote, m.lending_quote),
            (vault, 0, 1),
            "cycle {cycle}"
        );
    }
    assert_eq!(vault, 16_384);
    audit(&chain);
    // It cost her nothing: what she paid as fees is in the vault she owns.
    assert_eq!(
        (
            held(&chain, alice, f.base),
            held(&chain, alice, f.quote) + vault
        ),
        before
    );

    // A lender of less than one share's worth is refused.
    let b = Wrapper::push_from(&chain, bob);
    rejects!(chain, b.lend(market, false, 16_383));
    // One of almost two shares' worth gets one share.
    let deposit = 32_767_u64;
    assert_eq!(b.lend(market, false, deposit).get()?, 1);
    audit(&chain);
    let got = b.unlend(market, false, 1).get()?;
    assert_eq!(got, 24_575);
    assert_eq!(
        deposit - got,
        8_192,
        "the second lender's loss: a quarter of its deposit"
    );
    let taken = a.unlend(market, false, 1).get()?;
    assert_eq!(taken, 24_576);
    assert_eq!(
        held(&chain, alice, f.quote),
        before.1 + 8_192,
        "the first lender's gain"
    );
    audit(&chain);
    Ok(())
}

// ---------------------------------------------------------------- item 2

/// REVIEW-1 item 2 (pre-existing), case 1, AS IT IS TODAY: 129 one-lot
/// bids at prices 1 to 129 of one account, and nobody can arm a stop in
/// that market. The bids cost their maker 838,500 units of quote, all of
/// it refundable. Cancelling one of them is the only way out, and it is
/// the griefer's to do.
#[psibase::test_case(packages("Exchange"))]
fn review1_item2_one_account_fills_the_book_and_nobody_can_arm_a_stop(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    // (The relay is moved up first, so that prices up to 129 rest below it.)
    Wrapper::push_from(&chain, account!("trader"))
        .trade(f.market, false, 80_000_000, 0, 16)
        .get()?;
    let griefer = Wrapper::push_from(&chain, account!("bob"));
    let before = held(&chain, account!("bob"), f.quote);
    for price in 1..=129_u64 {
        griefer.limit(f.market, true, price, price * 100).get()?;
    }
    assert_eq!(
        before - held(&chain, account!("bob"), f.quote),
        129 * 130 / 2 * 100
    );
    for (who, sell, trigger, amount) in [
        (account!("alice"), true, 150, 100),
        (account!("lender"), false, 400, 40_000),
    ] {
        let before = state(&chain);
        let stop = Wrapper::push_from(&chain, who).stop(f.market, sell, trigger, amount);
        assert!(
            refused_with(&stop, "reduce ordinary book before enabling stops"),
            "{:?}",
            stop.trace.error
        );
        assert_eq!(state(&chain), before);
    }
    audit(&chain);
    // The griefer lets one go: stops can be armed again.
    griefer.cancel(f.market, true, 1).get()?;
    Wrapper::push_from(&chain, account!("alice"))
        .stop(f.market, true, 150, 100)
        .get()?;
    audit(&chain);
    Ok(())
}

/// Case 2, AS IT IS TODAY: 64 one-lot stops at 64 triggers of one account
/// (6,400 units of base, refundable) and no other trigger price can be
/// armed in that market by anybody; joining one of the 64 still works.
#[psibase::test_case(packages("Exchange"))]
fn review1_item2_one_account_fills_the_stop_prices_and_nobody_can_arm_another(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let griefer = Wrapper::push_from(&chain, account!("bob"));
    let before = held(&chain, account!("bob"), f.base);
    for trigger in 1..=64_u64 {
        griefer.stop(f.market, true, trigger, 100).get()?;
    }
    assert_eq!(before - held(&chain, account!("bob"), f.base), 6_400);
    let alice = Wrapper::push_from(&chain, account!("alice"));
    for (sell, trigger, amount) in [(true, 90, 100), (false, 110, 11_000)] {
        let before = state(&chain);
        let stop = alice.stop(f.market, sell, trigger, amount);
        assert!(
            refused_with(&stop, "stop price capacity"),
            "{:?}",
            stop.trace.error
        );
        assert_eq!(state(&chain), before);
    }
    alice.stop(f.market, true, 64, 100).get()?;
    audit(&chain);
    Ok(())
}

/// Case 3, AS IT IS TODAY: 64 one-unit loans at 64 prices of one account
/// (12,800 units of base as collateral, returned on repayment) and no
/// other loan price can be opened in that market, long or short; joining
/// one of the 64 still works.
#[psibase::test_case(packages("Exchange"))]
fn review1_item2_one_account_fills_the_loan_prices_and_nobody_can_borrow_at_another(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let lender = Wrapper::push_from(&chain, account!("lender"));
    lender.lend(f.market, false, 100_000_000).get()?;
    lender.lend(f.market, true, 1_000_000).get()?;
    let griefer = Wrapper::push_from(&chain, account!("bob"));
    let before = held(&chain, account!("bob"), f.base);
    for price in 1..=64_u64 {
        griefer.borrow(f.market, true, price, 1).get()?;
    }
    assert_eq!(before - held(&chain, account!("bob"), f.base), 64 * 200);
    let alice = Wrapper::push_from(&chain, account!("alice"));
    for (long, price) in [(true, 80), (false, 120)] {
        let before = state(&chain);
        let borrow = alice.borrow(f.market, long, price, 1);
        assert!(
            refused_with(&borrow, "credit price capacity"),
            "{:?}",
            borrow.trace.error
        );
        assert_eq!(state(&chain), before);
    }
    alice.borrow(f.market, true, 64, 1).get()?;
    audit(&chain);
    Ok(())
}

// ---------------------------------------------------------------- item 4

struct Dice(u64);
impl Dice {
    fn roll(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % below
    }
}

/// REVIEW-1 item 4: the service never adds its accounts up, so this does,
/// after EVERY action of a seeded random sequence of all of them. `audit`
/// sums the relay's reserves, the vaults, every level's offer and
/// proceeds, armed stops' principal, stop batches' unclaimed refund and
/// output, active loans' collateral and liquidated loans' surplus, per
/// market and token, and holds the sum to the cached total (EscrowTable)
/// and to what the token ledger says the book's escrow holds. An action
/// that is refused must leave every row of both services as it was.
#[psibase::test_case(packages("Exchange"))]
fn review1_item4_the_accounts_sum_to_the_cached_total_and_the_ledger_after_every_random_action(
    chain: Chain,
) -> Result<(), Error> {
    chain.start_block_at("2031-01-01T00:00:00Z".parse().unwrap());
    let f = setup(&chain, true)?;
    let m = f.market;
    let users = [
        account!("alice"),
        account!("bob"),
        account!("trader"),
        account!("lender"),
    ];
    // (Lending cash from the start, so that loans can be opened.)
    Wrapper::push_from(&chain, account!("lp"))
        .lend(m, false, 50_000_000)
        .get()?;
    Wrapper::push_from(&chain, account!("lp"))
        .lend(m, true, 500_000)
        .get()?;
    audit(&chain);
    let mut dice = Dice(0x5eed_2026_1202);
    let mut done: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for step in 0..260 {
        let user = users[dice.roll(4) as usize];
        let w = Wrapper::push_from(&chain, user);
        let before = state(&chain);
        let own_order = chain
            .open::<_, MakerTable>()
            .get_index_pk()
            .iter()
            .filter(|p| p.owner == user)
            .nth(dice.roll(3) as usize);
        let own_loan = chain
            .open::<_, BorrowerTable>()
            .get_index_pk()
            .iter()
            .find(|p| p.owner == user);
        let own_lent = chain
            .open::<_, LenderTable>()
            .get_index_pk()
            .iter()
            .find(|p| p.owner == user);
        let (name, ok): (&str, bool) = match dice.roll(19) {
            0 => {
                let price = 90 + dice.roll(12);
                (
                    "limit bid",
                    w.limit(m, true, price, (1 + dice.roll(40)) * price * 100)
                        .trace
                        .error
                        .is_none(),
                )
            }
            1 => (
                "limit ask",
                w.limit(m, false, 99 + dice.roll(12), (1 + dice.roll(40)) * 100)
                    .trace
                    .error
                    .is_none(),
            ),
            2 => (
                "cancel",
                own_order.is_some_and(|p| w.cancel(m, p.bid, p.price).trace.error.is_none()),
            ),
            3 => (
                "settle",
                own_order.is_some_and(|p| w.settle(m, p.bid, p.price).trace.error.is_none()),
            ),
            4 | 5 => (
                "sell",
                w.trade(m, true, 500 + dice.roll(30_000), 0, 256)
                    .trace
                    .error
                    .is_none(),
            ),
            6 | 7 => (
                "buy",
                w.trade(m, false, 50_000 + dice.roll(3_000_000), 0, 256)
                    .trace
                    .error
                    .is_none(),
            ),
            8 => {
                let base = dice.roll(2) == 0;
                (
                    "lend",
                    w.lend(
                        m,
                        base,
                        if base { 20_000 } else { 2_000_000 } + dice.roll(50_000),
                    )
                    .trace
                    .error
                    .is_none(),
                )
            }
            9 => (
                "unlend",
                own_lent.is_some_and(|p| {
                    w.unlend(m, p.base, 1 + dice.roll(p.shares))
                        .trace
                        .error
                        .is_none()
                }),
            ),
            10 => {
                let long = dice.roll(2) == 0;
                let price = if long {
                    95 + dice.roll(4)
                } else {
                    102 + dice.roll(4)
                };
                (
                    "borrow",
                    w.borrow(m, long, price, 1 + dice.roll(20))
                        .trace
                        .error
                        .is_none(),
                )
            }
            11 => (
                "repay",
                own_loan.is_some_and(|p| {
                    w.repay(m, p.long, p.price, 1 + dice.roll(p.units))
                        .trace
                        .error
                        .is_none()
                }),
            ),
            12 => (
                "claim",
                own_loan.is_some_and(|p| w.claim(m, p.long, p.price).trace.error.is_none()),
            ),
            13 | 14 => {
                let sell = dice.roll(2) == 0;
                let trigger = if sell {
                    97 + dice.roll(3)
                } else {
                    101 + dice.roll(3)
                };
                (
                    "stop",
                    w.stop(
                        m,
                        sell,
                        trigger,
                        if sell {
                            100 + dice.roll(3_000)
                        } else {
                            trigger * 100 + dice.roll(300_000)
                        },
                    )
                    .trace
                    .error
                    .is_none(),
                )
            }
            // A stop is left by the action that fits it: cancelled while
            // armed, claimed once triggered (one time in four the other
            // one is tried, and must be refused whole).
            // A stop is left by the action that fits it: cancelled while
            // armed, claimed once triggered (one time in four the other
            // one is tried, and must be refused whole). By whoever has one.
            15 | 16 => {
                let stops: Vec<_> = chain
                    .open::<_, StopPositionTable>()
                    .get_index_pk()
                    .iter()
                    .collect();
                let chosen = (!stops.is_empty())
                    .then(|| stops[dice.roll(stops.len() as u64) as usize].clone());
                let triggered = chosen.as_ref().is_some_and(|p| {
                    chain
                        .open::<_, StopPoolTable>()
                        .get_index_pk()
                        .get(&p.generation)
                        .unwrap()
                        .batch
                        .is_some()
                });
                let fitting = dice.roll(4) != 0;
                if triggered == fitting {
                    (
                        "claimstop",
                        chosen.is_some_and(|p| {
                            Wrapper::push_from(&chain, p.owner)
                                .claimstop(p.generation)
                                .trace
                                .error
                                .is_none()
                        }),
                    )
                } else {
                    (
                        "cancelstop",
                        chosen.is_some_and(|p| {
                            Wrapper::push_from(&chain, p.owner)
                                .cancelstop(p.generation)
                                .trace
                                .error
                                .is_none()
                        }),
                    )
                }
            }
            17 => {
                let lp = Wrapper::push_from(&chain, account!("lp"));
                if dice.roll(2) == 0 {
                    (
                        "addliq",
                        lp.addliq(m, 1 + dice.roll(2_000)).trace.error.is_none(),
                    )
                } else {
                    (
                        "remliq",
                        lp.remliq(m, 1 + dice.roll(2_000)).trace.error.is_none(),
                    )
                }
            }
            _ => {
                if dice.roll(2) == 0 {
                    ("process", w.process(m).trace.error.is_none())
                } else {
                    ("liquidate", w.liquidate(m, 16).trace.error.is_none())
                }
            }
        };
        let count = done.entry(name).or_default();
        if ok {
            count.0 += 1;
        } else {
            count.1 += 1;
            assert_eq!(
                state(&chain),
                before,
                "step {step}: a refused {name} changed a row"
            );
        }
        // THE SUM, after every action.
        audit(&chain);
    }
    println!("review1 item 4: (applied, refused) by action: {done:?}");
    // Not vacuous: every kind of action was applied at least once.
    for name in [
        "limit bid",
        "limit ask",
        "cancel",
        "settle",
        "sell",
        "buy",
        "lend",
        "unlend",
        "borrow",
        "repay",
        "claim",
        "stop",
        "cancelstop",
        "claimstop",
        "addliq",
        "remliq",
        "process",
        "liquidate",
    ] {
        assert!(
            done.get(name).is_some_and(|c| c.0 > 0),
            "no {name} was applied: {done:?}"
        );
    }
    // Something was liquidated and some stop triggered on the way.
    assert!(
        chain
            .open::<_, LoanTable>()
            .get_index_pk()
            .iter()
            .any(|g| !g.active && g.original_units > 0),
        "no liquidation"
    );
    assert!(
        chain
            .open::<_, StopBatchTable>()
            .get_index_pk()
            .iter()
            .next()
            .is_some(),
        "no stop batch"
    );
    Ok(())
}

// ---------------------------------------------------------------- item 6

/// REVIEW-1 item 6, AS IT IS TODAY (the matcher is not changed by this
/// work). A bid rests at the relay's own price. A sale of less than one
/// lot cannot take it; without stops armed the sale goes to the relay
/// instead, PAST the bid's price, and the book is left crossed (the relay
/// below a resting, active, untouched bid). With a stop armed in the
/// market the same sale stops at the level and executes nothing. No value
/// is created either way: the cached totals and the ledger agree.
#[psibase::test_case(packages("Exchange"))]
fn review1_item6_a_sublot_remainder_at_a_crossing_level_goes_past_it_only_when_no_stop_is_armed(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let market = Wrapper::push_from(&chain, account!("lp"))
        .create(f.base, f.quote, 10_000, 1_000_000, 100, 100)
        .get()?;
    Wrapper::push_from(&chain, account!("bob"))
        .limit(market, true, 100, 10_000)
        .get()?;
    let armed = chain.fork();
    Wrapper::push_from(&armed, account!("bob"))
        .stop(market, true, 50, 100)
        .get()?;
    let crossed = |c: &Chain| {
        let m = market_row(c, market);
        // The relay's base reserve at which its price is the bid's.
        m.x > crate::math::book_trigger(m.k.get(), true, 100, m.base_lot, m.quote_tick)
    };
    assert!(!crossed(&chain) && !crossed(&armed));
    let plain = Wrapper::push_from(&chain, account!("alice"))
        .trade(market, true, 99, 0, 16)
        .get()?;
    let aware = Wrapper::push_from(&armed, account!("alice"))
        .trade(market, true, 99, 0, 16)
        .get()?;
    // Unarmed: all 99 went to the relay, at less than the bid would pay
    // (99 units at 100 a lot of 100 are 9,900).
    assert_eq!((plain.0, plain.1), (99, 9_802));
    assert!(crossed(&chain), "the relay is past a resting bid");
    let bid = pool_at(&chain, market, true, 100);
    assert!(
        bid.active && bid.outgoing == 10_000 && bid.incoming == 0,
        "the bid was not touched"
    );
    // Armed: nothing executes.
    assert_eq!((aware.0, aware.1), (0, 0));
    assert!(!crossed(&armed));
    audit(&chain);
    audit(&armed);
    Ok(())
}

// ---------------------------------------------------------------- item 9

/// REVIEW-1 item 9: a lending or liquidity position that is taken back
/// whole is retired: its row is deleted (and its owner's event says
/// `gone`); the lists hold no empty rows.
#[psibase::test_case(packages("Exchange"))]
fn review1_item9_a_finished_lending_or_liquidity_position_leaves_no_row(
    chain: Chain,
) -> Result<(), Error> {
    let f = setup(&chain, true)?;
    let (lender, alice) = (account!("lender"), account!("alice"));
    let l = Wrapper::push_from(&chain, lender);
    let shares = l.lend(f.market, false, 1_000_000).get()?;
    l.unlend(f.market, false, shares - 1).get()?;
    assert_eq!(
        chain
            .open::<_, LenderTable>()
            .get_index_pk()
            .get(&(lender, f.market, false))
            .map(|r| r.shares),
        Some(1)
    );
    chain.finish_block();
    chain.take_events();
    l.unlend(f.market, false, 1).get()?;
    assert!(
        chain
            .open::<_, LenderTable>()
            .get_index_pk()
            .get(&(lender, f.market, false))
            .is_none(),
        "the row stayed"
    );
    let a = Wrapper::push_from(&chain, alice);
    a.addliq(f.market, 500).get()?;
    a.remliq(f.market, 500).get()?;
    assert!(
        chain
            .open::<_, LiquidityTable>()
            .get_index_pk()
            .get(&(alice, f.market))
            .is_none(),
        "the row stayed"
    );
    // The events that say so: one to each owner, `gone`.
    chain.finish_block();
    let mut gone = Vec::new();
    for e in chain.take_events() {
        if e.service != crate::SERVICE {
            continue;
        }
        let (_, body) = event_wire::unpack(&e.event).expect("a packed event");
        let (_, _, data) = event_wire::unpack_body(body).expect("an event's body");
        // The event by its NUMBER, as a subscriber finds it: a long name's number is a hash and does
        // not spell the name back.
        let number = u64::from_le_bytes(data[..8].try_into().unwrap());
        let name = exchange_core::events::NUMBERS
            .iter()
            .find(|(_, n)| *n == number)
            .map(|(name, _)| name.to_string())
            .unwrap_or_else(|| MethodNumber::new(number).to_string());
        if let Some(exchange_core::events::Event::PositionChanged(p)) =
            exchange_core::events::Event::unpack(&name, &data[8..])
        {
            if p.gone {
                gone.push((p.kind, p.a));
            }
        }
    }
    use exchange_core::events::position;
    assert_eq!(gone, [(position::LENDER, 0), (position::LIQUIDITY, 0)]);
    // And the lists.
    for (who, list) in [(lender, "lenders"), (alice, "liquidity")] {
        let reply = asked(
            &chain,
            Some(who),
            &format!("{{{list}(user:\"{who}\", first:10){{edges{{cursor}}}}}}"),
        );
        assert_eq!(
            reply["data"][list]["edges"].as_array().map(|e| e.len()),
            Some(0),
            "{reply}"
        );
    }
    audit(&chain);
    Ok(())
}

// --------------------------------------------------------------- item 10

/// Item 10 (the token ledger's reader). One action moves one account's
/// funds, its sender's: a trade that fills another account's order,
/// liquidates another's loan and triggers another's stop pays none of
/// them (each claims later, in its own action), so no payment out of the
/// book waits on a payment into it from somebody else. Held here for a
/// taker whose account number is below the other parties' and for one
/// above: the same trade, the same result, two transfers each. And the
/// transfer INTO the book is made before the one out of it, whatever the
/// tokens' numbers.
#[psibase::test_case(packages("Exchange"))]
fn review1_item10_a_trade_that_settles_others_positions_moves_only_its_senders_funds_into_the_book_first(
    chain: Chain,
) -> Result<(), Error> {
    chain.start_block_at("2031-01-01T00:00:00Z".parse().unwrap());
    let f = setup(&chain, true)?;
    let (low, high) = (account!("aaa"), account!("zzz"));
    let others = [account!("bob"), account!("lender"), account!("lp")];
    for taker in [low, high] {
        chain.new_account(taker)?;
        fund(&chain, taker, f.base, 5_000_000)?;
        fund(&chain, taker, f.quote, 500_000_000)?;
    }
    assert!(
        others
            .iter()
            .all(|o| low.value < o.value && o.value < high.value),
        "the takers' numbers are not on both sides"
    );
    let lender = Wrapper::push_from(&chain, account!("lender"));
    lender.lend(f.market, false, 100_000_000).get()?;
    lender.lend(f.market, true, 1_000_000).get()?;
    let bob = Wrapper::push_from(&chain, account!("bob"));
    bob.limit(f.market, true, 98, 98 * 100 * 30).get()?;
    bob.limit(f.market, false, 102, 3_000).get()?;
    bob.borrow(f.market, true, 96, 50).get()?;
    bob.borrow(f.market, false, 104, 50).get()?;
    bob.stop(f.market, true, 97, 2_000).get()?;
    bob.stop(f.market, false, 103, 300_000).get()?;
    audit(&chain);
    // The order of a transaction's ledger transfers: true = into a book.
    fn directions(trace: &TransactionTrace) -> Vec<bool> {
        fn walk(t: &ActionTrace, out: &mut Vec<bool>) {
            if t.action.service == psibase::services::tokens::SERVICE
                && t.action.method == MethodNumber::from("transfer")
            {
                // (By the memo the exchange gives each of the two.)
                let has = |words: &[u8]| t.action.rawData.windows(words.len()).any(|w| w == words);
                assert!(has(b"exchange commitment") != has(b"exchange settlement"));
                out.push(has(b"exchange commitment"));
            }
            for inner in &t.inner_traces {
                if let InnerTraceEnum::ActionTrace(a) = &inner.inner {
                    walk(a, out);
                }
            }
        }
        let mut out = Vec::new();
        for a in &trace.action_traces {
            walk(a, &mut out);
        }
        out
    }
    for sell in [true, false] {
        let amount = if sell { 60_000 } else { 6_000_000 };
        let mut results = Vec::new();
        for taker in [low, high] {
            let fork = chain.fork();
            let loans = fork
                .open::<_, LoanBookTable>()
                .get_index_pk()
                .iter()
                .count();
            let result = Wrapper::push_from(&fork, taker).trade(f.market, sell, amount, 0, 256);
            assert_eq!(
                directions(&result.trace),
                [true, false],
                "{taker} sell {sell}: into the book, then out of it"
            );
            let (used, out, _) = result.get()?;
            assert!(used > 0 && out > 0);
            // It did settle others' positions: a loan was liquidated, a stop triggered, an order filled.
            assert!(
                fork.open::<_, LoanBookTable>()
                    .get_index_pk()
                    .iter()
                    .count()
                    < loans,
                "no liquidation"
            );
            assert!(
                fork.open::<_, StopBatchTable>()
                    .get_index_pk()
                    .iter()
                    .next()
                    .is_some(),
                "no stop triggered"
            );
            assert!(pool_at(&chain, f.market, sell, if sell { 98 } else { 102 }).incoming == 0);
            assert!(
                fork.open::<_, PoolTable>()
                    .get_index_pk()
                    .iter()
                    .any(|p| p.bid == sell && p.incoming > 0),
                "no order filled"
            );
            audit(&fork);
            results.push((used, out));
        }
        assert_eq!(
            results[0], results[1],
            "the taker's number changed the trade"
        );
    }
    Ok(())
}
