//! Direct tests of the exit queue (2f): what no vector this build plays
//! reaches. Each was written for a planted fault the vectors passed
//! (`service/tests/faults`: Q27, Q32, Q33, Q46, Q21b), and checks what a
//! person or another service can read: a token row's amount, a share
//! token's supply, the pool's figures, an event, a payment.

use super::bench::*;
use super::direct::world;
use crate::params::part;
use crate::rules::queue_row;
use crate::{MarginParams, Pair};
use psibase::*;

fn none() -> Pair {
    Pair { base: 0, quote: 0 }
}

pub(super) fn ex(b: &Bench, who: AccountNumber) -> crate::Actions<ChainPusher<'_>> {
    crate::Wrapper::push_from(&b.chain, who)
}

/// An action that must be accepted.
pub(super) fn sent(what: &str, trace: &TransactionTrace) {
    assert_eq!(refusal(trace), None, "{what}");
}

/// The market's parameters, by `ex`.
pub(super) fn set_params(b: &Bench, market: u32, params: MarginParams) {
    sent("setParams", &ex(b, EX).setParams(market, params).trace);
}

fn open_queue(b: &Bench) {
    sent("setOpen(QUEUE)", &ex(b, EX).setOpen(part::QUEUE).trace);
}

/// `exitPool` behind QUEUE: `who` asks to leave with `shares`.
pub(super) fn ask(b: &Bench, who: AccountNumber, market: u32, shares: u64) {
    sent(
        "exitPool",
        &ex(b, who).exitPool(market, shares, none()).trace,
    );
}

/// `enterPool` with `base` and `quote`: the shares it minted.
pub(super) fn enter(b: &Bench, who: AccountNumber, market: u32, base: u64, quote: u64) -> u64 {
    ex(b, who)
        .enterPool(market, base, quote, 0)
        .get()
        .expect("an entry")
        .shares
}

/// Rule 18 (e): a further request of an account whose generation is the
/// joining one stays in it and gains the new units. The public event 12
/// and the account's event 14 name generation 1 again, and the market has
/// the one generation. (No vector this build plays has an account ask
/// twice while its generation takes joiners.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_further_request_stays_in_the_generation_that_takes_joiners(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let shares = enter(&b, bob, market, 50_000_000, 5_000_000_000);
    assert!(shares >= 15_000_000, "the fixture: bob's shares {shares}");
    open_queue(&b);
    ask(&b, bob, market, 10_000_000);
    assert_eq!(b.exit(bob, market).map(|e| e.g), Some(1));
    super::events::taken2(&b.chain);

    ask(&b, bob, market, 5_000_000);
    let said = super::events::taken2(&b.chain);
    // Event 12 (public): one, of generation 1, still open. Event 14 (bob's): generation 1, all he put in.
    let queue: Vec<_> = said
        .iter()
        .filter(|(_, index, _)| *index == crate::ui::QUEUE_CHANGED)
        .map(|(_, _, e)| (e["fields"][1].clone(), e["fields"][8].clone()))
        .collect();
    assert_eq!(
        queue,
        vec![(1.into(), true.into())],
        "the further request's queueChanged: {said:#?}"
    );
    let exit: Vec<_> = said
        .iter()
        .filter(|(_, index, _)| *index == crate::ui::EXIT_CHANGED)
        .map(|(_, _, e)| (e["fields"][2].clone(), e["fields"][10].clone()))
        .collect();
    assert_eq!(
        exit,
        vec![(1.into(), "15000000".into())],
        "the further request's exitChanged: {said:#?}"
    );
    // What the queries answer from: the newest generation is 1, and it is the only one.
    let q = b.queue(market).expect("the queue's row");
    assert_eq!(
        (q.qg, q.live.clone(), b.qgens(market).len()),
        (1, vec![1], 1)
    );
    // (A share that a slice retired stays in QUEUE(M) until its leaver burns it.)
    assert_eq!(
        b.at(b.market(market).share_token, queue_row(EX, market)),
        15_000_000,
        "all bob put in is in QUEUE(M)"
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}

/// `live-2.md` derivation 7 and rule 18b: what the queries answer as
/// claimable for a row IS what `claimExit` then pays, with what the row
/// was owed when it asked again. Bob asks, a slice pays his generation,
/// he asks again (what he had earned is written down as owed), new money
/// nets the rest (4n: the generation is closed, no slice follows), and
/// the figure is compared with the payment.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn what_an_exit_may_claim_is_what_the_claim_pays_with_what_the_row_was_owed(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    enter(&b, bob, market, 50_000_000, 5_000_000_000);
    open_queue(&b);
    ask(&b, bob, market, 10_000_000);
    ask(&b, bob, market, 10_000_000);
    let e = b.exit(bob, market).expect("bob's row");
    assert!(
        e.owed_base > 0 && e.owed_quote > 0,
        "the fixture: nothing was written down as owed at the further request: {e:?}"
    );
    // An entry of more shares than wait: all of them are paid for at once.
    let minted = enter(&b, alice, market, 30_000_000, 3_000_000_000);
    let (e, gen) = (
        b.exit(bob, market).expect("bob's row"),
        b.qgen(market, 1).expect("generation 1"),
    );
    assert!(
        minted > 20_000_000 && gen.qr == 0,
        "the fixture: shares still wait ({} of them, {minted} minted)",
        gen.qr
    );

    let (waiting, claimable) =
        crate::rules::queue::exit_figures(&e, &gen).expect("the figures fit");
    let had = (b.spot(bob, base), b.spot(bob, quote));
    sent("claimExit", &ex(&b, bob).claimExit(market).trace);
    let paid = [b.spot(bob, base) - had.0, b.spot(bob, quote) - had.1];
    assert_eq!(
        (waiting, claimable),
        (0, paid),
        "what the query answers as claimable, and what the claim paid"
    );
    assert!(
        paid[0] > e.owed_base && paid[1] > e.owed_quote,
        "the claim paid what was owed and what was earned after it: {paid:?}"
    );
    assert!(
        b.exit(bob, market).is_none(),
        "nothing of the row waited: it goes"
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}

/// Rule 18b (2): the market's LAST exit row burns all of RETIRED. A
/// cancel returns the shares of a row that still wait, rounded down, and
/// the part of a share that leaves stays waiting for the rows that
/// remain (18c): the last leaver's generation then holds a share more
/// than he put in. When it is retired and he claims, no share may be
/// left behind: QUEUE(M) holds nothing, and the supply of the share
/// token is T again (I5' with nobody waiting).
///
/// The slices are made by entries alone (4n, with the rate at 0), in a
/// pool of one base and one quote a share, so that each retires exactly
/// the shares it mints.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_last_leaver_burns_every_retired_share(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let (carol, dave) = (b.account("carol"), b.account("dave"));
    for who in [carol, dave] {
        b.fund(who, base, 10_000_000);
        b.fund(who, quote, 10_000_000);
    }
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 1_000_000_000, 1000)
        .id() as u32;
    let share = b.market(market).share_token;
    // (An entry of as much of each token mints as many shares.)
    for who in [bob, carol, dave] {
        assert_eq!(enter(&b, who, market, 1_000_000, 1_000_000), 1_000_000);
    }
    set_params(
        &b,
        market,
        MarginParams {
            exitRatePpm: 0,
            ..MarginParams::DEFAULTS
        },
    );
    open_queue(&b);

    // Bob and carol wait with 10 shares each; an entry of one share retires one of the 20.
    ask(&b, bob, market, 10);
    ask(&b, carol, market, 10);
    assert_eq!(enter(&b, alice, market, 1, 1), 1);
    // Dave joins them with 19: half of what waits is his.
    ask(&b, dave, market, 19);
    assert_eq!(
        b.qgens(market)
            .iter()
            .map(|g| (g.g, g.qr, g.n))
            .collect::<Vec<_>>(),
        vec![(1, 38, 3)],
        "the fixture: one generation of three rows"
    );
    // Bob cancels: 9 of his 10 come back (9.5 wait for him), and he burns the share that was retired.
    let had = b.spot(bob, share);
    sent("bob's cancelExit", &ex(&b, bob).cancelExit(market).trace);
    assert_eq!(b.spot(bob, share), had + 9);
    // Carol cancels: 9 of her 10 come back (9 and two thirds wait for her). Nothing retired is left to burn.
    let had = b.spot(carol, share);
    sent(
        "carol's cancelExit",
        &ex(&b, carol).cancelExit(market).trace,
    );
    assert_eq!(b.spot(carol, share), had + 9);
    // Dave alone: 20 shares wait for him, one more than he put in.
    let (q, e) = (
        b.queue(market).expect("the queue's row"),
        b.exit(dave, market).expect("dave's row"),
    );
    assert_eq!(
        (
            q.rows,
            q.retired,
            b.qgen(market, 1).map(|g| g.qr),
            e.shares_in
        ),
        (1, 0, Some(20), 19),
        "the fixture: the leavers before dave left him a share"
    );
    assert_eq!(b.at(share, queue_row(EX, market)), 20);
    // New money retires all 20, and dave claims: his row goes.
    assert_eq!(enter(&b, alice, market, 20, 20), 20);
    let had = (b.spot(dave, base), b.spot(dave, quote));
    sent("dave's claimExit", &ex(&b, dave).claimExit(market).trace);
    assert!(
        b.spot(dave, base) > had.0 && b.spot(dave, quote) > had.1,
        "dave was paid nothing"
    );
    assert_eq!(b.exits(), Vec::new(), "an exit row is left");

    // Nobody waits: no share is left in QUEUE(M), none is counted as retired, and the supply is T.
    let (token, pool) = (b.token_row(share), b.pool(market));
    assert_eq!(
        b.at(share, queue_row(EX, market)),
        0,
        "a retired share nobody can burn stays in QUEUE(M)"
    );
    assert_eq!(b.queue(market).map(|q| q.retired), Some(0));
    assert_eq!(
        token.issued - token.retired,
        pool.t,
        "the share token's supply is not T"
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}

/// What a slice takes from one of the pool's figures for `k` shares of `t`.
fn part(figure: u64, k: u64, t: u64) -> u64 {
    (figure as u128 * k as u128 / t as u128) as u64
}

/// Rule 18s over several live generations: every generation's shares are
/// paid for at the pool's figures AS THEY STOOD BEFORE THE SLICE, "so a
/// share of the slice is paid for at the same figures whichever
/// generation it is of". After one slice that retires two generations
/// whole, each of the pool's four figures has fallen by `floor(figure *
/// k / T)` for each generation's `k`, at the figures read before it.
///
/// A slice that paid the second generation at what the first left would
/// differ only by rounding, and only in a slice that is a large part of
/// the pool: the pool is traded a little until the two differ by an atom
/// in some figure (the test says so), and then the slice is made.
///
/// Two generations live at once: alice's is netted down to 256 shares by
/// her own entry, at 2^68 units a share, so that bob's request of 3 *
/// 2^44 shares does not fit under 2^112 units and opens the next (18 (c),
/// (d)).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn every_generation_of_a_slice_is_paid_at_the_figures_before_the_slice(
    chain: Chain,
) -> Result<(), Error> {
    let mut b = Bench::new(chain);
    let (alice, bob) = (b.account("alice"), b.account("bob"));
    let (base, quote) = (b.token(4, true), b.token(4, true));
    for who in [alice, bob] {
        b.fund(who, base, 1 << 48);
        b.fund(who, quote, 1 << 48);
    }
    let k44 = 1u64 << 44;
    let market = b
        .create_market(alice, base, quote, 2 * k44, 2 * k44, 1000)
        .id() as u32;
    enter(&b, bob, market, 3 * k44, 3 * k44);
    // No slice by the rate until the one that is looked at.
    set_params(
        &b,
        market,
        MarginParams {
            exitRatePpm: 0,
            ..MarginParams::DEFAULTS
        },
    );
    open_queue(&b);
    ask(&b, alice, market, k44);
    enter(&b, alice, market, k44 - 256, k44 - 256);
    ask(&b, bob, market, 3 * k44);
    let waiting = |b: &Bench| {
        b.qgens(market)
            .iter()
            .map(|g| (g.g, g.qr))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (b.queue(market).map(|q| q.live), waiting(&b)),
        (Some(vec![1, 2]), vec![(1, 256), (2, 3 * k44)]),
        "the fixture: two live generations"
    );

    // Trades move the pool's figures by a few atoms until paying generation 2 at what generation 1 left
    // would give another atom in some figure than paying it at the figures before the slice.
    let (k1, k2) = (256, 3 * k44);
    let apart = |b: &Bench| {
        let p = b.pool(market);
        [p.x, p.fx, p.y, p.fy]
            .iter()
            .any(|a| part(*a, k2, p.t) != part(*a - part(*a, k1, p.t), k2, p.t - k1))
    };
    let mut trades = 0;
    while !apart(&b) {
        assert!(
            trades < 60,
            "the fixture: no pool figures found that tell the two apart"
        );
        b.take(
            alice,
            market,
            0,
            0,
            1_000_002 + 7_919 * trades,
            ratio(2, 1),
            0,
        )
        .ok();
        trades += 1;
    }
    // The rate that retires everything that waits at the next clock step.
    set_params(
        &b,
        market,
        MarginParams {
            exitRatePpm: 1_000_000,
            exitDay: 1,
            ..MarginParams::DEFAULTS
        },
    );
    let (p, q) = (b.pool(market), b.queue(market).expect("the queue's row"));
    assert!(
        apart(&b) && waiting(&b) == vec![(1, k1), (2, k2)],
        "the fixture: setParams made a slice"
    );

    sent("poke", &ex(&b, alice).poke(market).trace);
    let (after, q2) = (b.pool(market), b.queue(market).expect("the queue's row"));
    assert_eq!(
        (q2.live.clone(), q2.retired - q.retired, after.t),
        (Vec::<u32>::new(), k1 + k2, p.t - k1 - k2),
        "the slice retired everything that waited"
    );
    let left = |a: u64| a - part(a, k1, p.t) - part(a, k2, p.t);
    assert_eq!((after.x, after.fx, after.y, after.fy), (left(p.x), left(p.fx), left(p.y), left(p.fy)), "the pool's figures after the slice (X, FX, Y, FY), from those before it {p:?} (after {trades} trades)");
    // What left the figures was put aside for the leavers, to the atom.
    let aside =
        |a: u64, f: u64| part(a, k1, p.t) + part(f, k1, p.t) + part(a, k2, p.t) + part(f, k2, p.t);
    assert_eq!(
        (q2.due_base - q.due_base, q2.due_quote - q.due_quote),
        (aside(p.x, p.fx), aside(p.y, p.fy))
    );
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}

/// Rule 4n (A2 of 2026-12-18): the entry's slice changes neither
/// `paid_at` nor `qcarry`. What the rate has not yet paid as a whole
/// share is carried to the next clock step, also when an entry nets
/// against the queue in between: with a rate of about half a share a
/// second and an entry of one share every second, the queue retires the
/// share each entry nets AND the rate's part of the time that passed,
/// to within a share. (An entry that dropped the carry would leave the
/// rate paying nothing: no single second pays a whole share.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn an_entry_that_nets_keeps_the_part_of_a_share_the_rate_carried(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 1_000_000_000, 1000)
        .id() as u32;
    assert_eq!(enter(&b, bob, market, 1_000_000, 1_000_000), 1_000_000);
    // 43 millionths of all shares a day: under half a share a second in this pool.
    let params = MarginParams {
        exitRatePpm: 43,
        ..MarginParams::DEFAULTS
    };
    set_params(&b, market, params);
    open_queue(&b);
    ask(&b, bob, market, 1_000);
    let (shares, began) = (
        b.pool(market).t,
        b.queue(market).expect("the queue's row").paid_at,
    );
    let a_second = params.exitRatePpm as u128 * shares as u128;
    let whole = params.exitDay as u128 * 1_000_000;
    assert!(
        2 * a_second < whole,
        "the fixture: a second or two pay no whole share"
    );

    let entries: u64 = 12;
    for _ in 0..entries {
        assert_eq!(
            enter(&b, alice, market, 1, 1),
            1,
            "the fixture: an entry of one share"
        );
    }
    let q = b.queue(market).expect("the queue's row");
    let seconds = (q.paid_at - began) as u128;
    assert!(
        seconds >= entries as u128,
        "the fixture: every entry is in a later block"
    );
    // What the rate pays in that time; the pool's shares fall by what it retires, so under a share less.
    let by_rate = (a_second * seconds / whole) as u64;
    assert!(
        by_rate >= 5,
        "the fixture: the rate pays whole shares in {seconds} s"
    );
    let retired = q.retired - entries;
    assert!(retired == by_rate || retired + 1 == by_rate, "the queue retired {retired} shares beside the {entries} the entries netted; the rate pays {by_rate} in {seconds} s");
    b.sound();
    assert_eq!(b.audit2(), Vec::<String>::new());
    Ok(())
}
