//! THE MEASUREMENTS of package B2 that exist at sub-stages 2a, 2b and 2f
//! (`WORK-PACKAGES-2.md`, "Measure and report"; `actions-2.md` rule 18 (g),
//! "TO MEASURE (B2): the cost of a slice over 8 generations").
//!
//! NOT ASSURANCE. These two tests print figures (`MEASURE` lines) and hold
//! only what a figure needs to mean what its line says: the action was
//! accepted, it was billed, the queue had the generations the line names.
//!
//! HOW A FIGURE IS TAKEN. The chain bills as a network does: the resource
//! service (`VirtualServer`) is installed and enabled with a token of the
//! test's, and each measured action is ONE transaction of its own block,
//! paid by its sender. Of each:
//! - TIME: `total_time` of the `ex` action in the transaction's trace (the
//!   node's own count, the action with everything it called), and `cpu_ns`
//!   as the resource service billed the whole transaction;
//! - BILLED BYTES: what the transaction's actions stored, added and
//!   removed, as `transact` settled it (`TransactionTrace::storage_settled`),
//!   and what they wrote to the write-only database. (A row rewritten at the
//!   size it had counts nothing. The token service logs every transfer in a
//!   row of its own, with the memo and the data `ex` gave it: that row is
//!   most of what an action of `ex` stores.)
//! - FUEL: the billing event the resource service sent the payer: what the
//!   network, the time and the disk cost, in the billing token's smallest
//!   unit AT A NEW CHAIN'S PRICES (prices move with use on a live network).
//! Time is the machine's and the moment's: an action is repeated and every
//! run printed; the least is the figure.

use super::bench::*;
use crate::params::part;
use crate::tables::*;
use crate::{MarginParams, Pair};
use psibase::services::token_types::{Precision, Quantity};
use psibase::services::tokens::{self, Address, Terms, TokenSettings, TransferFlags};
use psibase::services::virtual_server as vs;
use psibase::tester::PRODUCER_ACCOUNT;
use psibase::*;

/// Billing, as `VirtualServer`'s own tests turn it on: a token nobody can
/// take back, fuel for the producer and for every account that will send a
/// measured transaction, then `enable_billing`. From here on a transaction
/// is paid by its sender.
fn bill(chain: &Chain, payers: &[AccountNumber]) -> Result<u32, Error> {
    let (issuer, fees) = (acct("fuelmint"), acct("fees"));
    chain.new_account(issuer)?;
    chain.new_account(fees)?;
    let t = |who: AccountNumber| tokens::Wrapper::push_from(chain, who);
    let supply = 21_000_000_000_0000u64;
    let token = t(issuer)
        .create(Precision::new(4).unwrap(), Quantity::from(supply))
        .get()?;
    t(issuer)
        .mint(token, Quantity::from(supply), memo(""))
        .get()?;
    for setting in [
        TokenSettings::UNRECALLABLE,
        TokenSettings::UNFREEZABLE,
        TokenSettings::UNCANCELLABLE,
    ] {
        t(issuer).setTokenConf(token, setting).get()?;
    }
    for account in [fees, PRODUCER_ACCOUNT]
        .into_iter()
        .chain(payers.iter().copied())
    {
        t(account).accept(token).get()?;
        t(account).setState(token, tokens::STATE_ACCEPT).get()?;
    }
    let send = |to: Address, amount: u64| {
        t(issuer).transfer(
            token,
            Address::own(issuer),
            to,
            amount.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    vs::Wrapper::push(chain).init().get()?;
    let login = chain.login(PRODUCER_ACCOUNT, vs::SERVICE)?;
    chain.finish_block();
    chain
        .propose::<vs::Wrapper>(PRODUCER_ACCOUNT, vs::SERVICE)
        .init_billing(fees, token)
        .get()?;
    let asked: serde_json::Value = chain.graphql_auth(
        vs::SERVICE,
        &format!(
            r#"query {{ userResources(account: "{PRODUCER_ACCOUNT}") {{ bufferCapacityUnits }} }}"#
        ),
        &login,
    )?;
    let buffer: u64 = asked["data"]["userResources"]["bufferCapacityUnits"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("no buffer capacity in {asked}"))?;
    send(vs::fuel_address(PRODUCER_ACCOUNT, None), buffer).get()?;
    send(Address::own(PRODUCER_ACCOUNT), 50_000_0000).get()?;
    for account in payers {
        send(vs::fuel_address(*account, None), 20_000_0000).get()?;
    }
    chain
        .propose::<vs::Wrapper>(PRODUCER_ACCOUNT, vs::SERVICE)
        .enable_billing()
        .get()?;
    chain.finish_block();
    chain.take_events();
    Ok(token)
}

fn ex(b: &Bench, who: AccountNumber) -> crate::Actions<ChainPusher<'_>> {
    crate::Wrapper::push_from(&b.chain, who)
}

fn walk<'a>(a: &'a ActionTrace, out: &mut Vec<&'a ActionTrace>) {
    out.push(a);
    for inner in &a.inner_traces {
        if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
            walk(child, out);
        }
    }
}

/// One measured transaction: `push` sends it (the block before it is
/// finished first, so it is the first of its block and its events are its
/// own). Prints the line and answers the number of `ex`'s events.
fn measured(
    b: &Bench,
    label: &str,
    payer: AccountNumber,
    push: impl FnOnce() -> TransactionTrace,
) -> usize {
    b.chain.finish_block();
    b.chain.take_events();
    let trace = push();
    assert!(
        trace.error.is_none(),
        "{label}: refused: {:?}",
        trace.error_text()
    );
    let mut all = Vec::new();
    for root in &trace.action_traces {
        walk(root, &mut all);
    }
    let whole: i64 = trace
        .action_traces
        .iter()
        .map(|a| a.total_time.ticks())
        .sum();
    let own = all
        .iter()
        .find(|a| a.action.service == EX && a.action.sender == payer)
        .unwrap_or_else(|| panic!("{label}: no action of ex by {payer} in the trace"));
    let mut beneath = Vec::new();
    walk(own, &mut beneath);
    // What `ex` asked of the token service, by action.
    let mut asked: std::collections::BTreeMap<String, usize> = Default::default();
    for a in beneath
        .iter()
        .filter(|a| a.action.service == TOKENS && a.action.sender == EX)
    {
        *asked.entry(a.action.method.to_string()).or_default() += 1;
    }
    let asked = asked
        .iter()
        .map(|(method, n)| format!("{method} {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let stored = trace
        .storage_settled()
        .unwrap_or_else(|| panic!("{label}: the transaction was not settled"));
    b.chain.finish_block();
    let (mut events, mut event_bytes, mut billed) = (0, 0, None);
    for e in b.chain.take_events() {
        if e.kind != 0 {
            continue;
        }
        let Some(u) = unpack_event(&e.event) else {
            continue;
        };
        if u.service == EX {
            events += 1;
            event_bytes += e.event.len();
        } else if u.service == vs::SERVICE && u.r#type & ((1 << 56) - 1) == vs::UI_EVENT_BILLED {
            billed = vs::Billed::unpack(&u.data)
                .filter(|x| x.account == payer)
                .or(billed);
        }
    }
    let f = billed.unwrap_or_else(|| panic!("{label}: {payer} was sent no billing event"));
    println!(
        "MEASURE {label} | time: ex action {} ns, transaction {} ns in the trace, {} ns billed | bytes: stored +{} -{} (billed net {}), write-only {}, transaction {} | fuel: net {} + cpu {} + disk {} = {} | asked of tokens: {} | {} events of ex ({} bytes)",
        own.total_time.ticks(),
        whole,
        f.cpu_ns,
        stored.user.objectiveAdded,
        stored.user.objectiveRemoved,
        f.disk_bytes,
        stored.user.writeOnlyAdded,
        f.net_bytes,
        f.net_cost,
        f.cpu_cost,
        f.disk_cost,
        f.cost,
        if asked.is_empty() { "nothing" } else { asked.as_str() },
        events,
        event_bytes
    );
    events
}

const RUNS: usize = 5;

#[psibase::test_case(packages("Tokens", "Ex", "VirtualServer", "StagedTx"))]
fn measure_the_actions_of_2a_2b_and_2f(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = super::direct::world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    crate::Wrapper::push_from(&b.chain, EX)
        .setOpen(part::MARGIN | part::BAND | part::QUEUE)
        .get()?;
    // (Read before billing is on: the bench reads a row of the token service as `ex`, which buys no fuel here.)
    let shares = b.spot(alice, b.market(market).share_token);
    bill(&b.chain, &[alice, bob])?;
    let dear = ratio(110, 1);

    // ---- 2a: the moves (rule 12), a take from the spot row for comparison, a margin take (9m).
    measured(
        &b,
        "toMargin, the first (makes the margin row)",
        bob,
        || ex(&b, bob).toMargin(market, quote, 10_000_000_000).trace,
    );
    measured(&b, "toMargin, the row is there", bob, || {
        ex(&b, bob).toMargin(market, quote, 1_000_000_000).trace
    });
    for run in 0..RUNS {
        measured(
            &b,
            &format!("take from the spot row, the pool alone (run {run})"),
            bob,
            || ex(&b, bob).take(market, 0, 0, 10_000, dear, 0).trace,
        );
    }
    measured(
        &b,
        "margin take, the pool alone, the first (makes the margin row of what it buys)",
        bob,
        || ex(&b, bob).take(market, 1, 0, 10_000, dear, 0).trace,
    );
    for run in 0..RUNS {
        measured(
            &b,
            &format!("margin take, the pool alone (run {run})"),
            bob,
            || ex(&b, bob).take(market, 1, 0, 10_000, dear, 0).trace,
        );
    }
    // Two resting asks of alice's above the pool's price, and a margin take up to a price beyond both.
    for limit in [ratio(8009, 80), ratio(801, 8)] {
        ex(&b, alice)
            .placeLimit(crate::OrderInput {
                market,
                mode: 0,
                side: 1,
                amount: 200_000,
                limit,
                kind: 1,
            })
            .get()?;
    }
    let mut crossed = 0;
    measured(&b, "margin take, the pool and resting levels", bob, || {
        let r = ex(&b, bob).take(market, 1, 0, 1_500_000, ratio(802, 8), 0);
        crossed = r.get().map(|r| r.levels).unwrap_or(0);
        r.trace
    });
    println!("MEASURE (the take above had {crossed} level legs)");
    measured(&b, "toSpot", bob, || {
        ex(&b, bob).toSpot(market, base, 1_000).trace
    });
    measured(&b, "credit", bob, || ex(&b, bob).credit(market).trace);

    // ---- 2b: C1 with no lend level and no queue (the clock and the average advance).
    for run in 0..RUNS {
        measured(
            &b,
            &format!("poke: C1, 0 lend levels, no queue (run {run})"),
            bob,
            || ex(&b, bob).poke(market).trace,
        );
    }

    // ---- 2f: the exit queue.
    let none = || Pair { base: 0, quote: 0 };
    measured(&b, "exitPool behind QUEUE, the market's first (makes the queue's row, a generation's and the leaver's)", alice, || ex(&b, alice).exitPool(market, shares / 8, none()).trace);
    measured(
        &b,
        "exitPool behind QUEUE, a further request (joins its own generation)",
        alice,
        || ex(&b, alice).exitPool(market, shares / 8, none()).trace,
    );
    for run in 0..RUNS {
        let said = measured(
            &b,
            &format!("poke: C1 with a slice over 1 live generation (run {run})"),
            bob,
            || ex(&b, bob).poke(market).trace,
        );
        assert_eq!(said, 3, "the poke made no slice of one generation");
    }
    for run in 0..RUNS {
        measured(
            &b,
            &format!("claimExit, a part (the row stays) (run {run})"),
            alice,
            || ex(&b, alice).claimExit(market).trace,
        );
    }
    measured(&b, "enterPool with 4n's net against the queue", bob, || {
        ex(&b, bob)
            .enterPool(market, 1_000_000, 100_000_000, 0)
            .trace
    });
    measured(
        &b,
        "cancelExit (the row goes, its generation is swept, the last retired shares burnt)",
        alice,
        || ex(&b, alice).cancelExit(market).trace,
    );
    assert!(
        b.queue(market)
            .is_some_and(|q| q.live.is_empty() && q.rows == 0),
        "the queue is not empty after the cancel"
    );

    // ---- 18 (g): a slice over MORE live generations than actions reach in a pool of this size. The rows
    // are SET BY HAND (the tester writes them, with the tree's coders): the shares that wait in one
    // generation are spread over `k`, and the queue's row names them all. A slice then reads, pays and
    // writes `k` rows and says `k` events 12; what it costs does not depend on who the leavers are.
    measured(
        &b,
        "exitPool behind QUEUE (a new generation after the queue emptied)",
        alice,
        || ex(&b, alice).exitPool(market, shares / 4, none()).trace,
    );
    for k in [1u32, 2, 3, 4, 6, 8, 16, 32] {
        b.chain.finish_block();
        // (What names the head's state delta is kept as it is: the tester's writes between blocks are
        // made the head's state with it.)
        let status: StatusRow = b
            .chain
            .kv_get(StatusRow::DB, &status_key())
            .unwrap()
            .expect("the status row");
        let head = status.head.expect("a head block").blockId;
        let reference = b
            .chain
            .delta_ref(&head)
            .expect("the head's entry names its state delta");
        let mut q = b.queue(market).expect("the queue's row");
        let rows = b.qgens(market);
        let first = rows.first().expect("a generation").clone();
        let waiting: u64 = rows.iter().map(|g| g.qr).sum();
        let each = waiting / k as u64;
        let mut written = Vec::new();
        for i in 0..k {
            let qr = if i == 0 {
                waiting - each * (k as u64 - 1)
            } else {
                each
            };
            let mut row = QGenRow {
                market,
                g: first.g + i,
                qr,
                qs: (qr as u128) << 32,
                n: 1,
                ..first.clone()
            };
            if i != 0 {
                (row.due_base, row.due_quote) = (0, 0);
            }
            let mut key = psio::to_key(&(EX, QGenTable::TABLE_INDEX));
            key.extend_from_slice(&psio::to_key(&0u8));
            key.extend_from_slice(&psio::to_key(&(market, row.g)));
            b.chain
                .kv_put_bytes(DbId::Service, &key, &psio::to_pssz(&row));
            written.push(row.g);
        }
        q.live = written.clone();
        q.qg = *written.last().expect("k is not 0");
        let mut key = psio::to_key(&(EX, QueueTable::TABLE_INDEX));
        key.extend_from_slice(&psio::to_key(&0u8));
        key.extend_from_slice(&psio::to_key(&market));
        b.chain
            .kv_put_bytes(DbId::Service, &key, &psio::to_pssz(&q));
        b.chain.commit_state_with_delta(&reference);
        assert_eq!(
            b.queue(market).map(|q| q.live),
            Some(written),
            "the rows set by hand are not what the chain reads"
        );
        for run in 0..3 {
            let said = measured(
                &b,
                &format!(
                    "poke: C1 with a slice over {k} live generations, rows set by hand (run {run})"
                ),
                bob,
                || ex(&b, bob).poke(market).trace,
            );
            // The clock's event, the pool's, and one event 12 a generation paid: the rows set by hand were read.
            assert_eq!(
                said,
                2 + k as usize,
                "the slice over {k} generations said {said} events"
            );
        }
    }
    Ok(())
}

/// THREE LIVE GENERATIONS REACHED BY ACTIONS ALONE: the set-up of the
/// vector `exit-queue-three-generations` (a pool of 5 * 2^44 shares,
/// `exit_rate_ppm` 160,000; its ten steps in one block), then, ten minutes
/// later, the slice and the four claims, measured. It says what a slice
/// over rows that actions made costs, beside the rows set by hand above.
#[psibase::test_case(packages("Tokens", "Ex", "VirtualServer", "StagedTx"))]
fn measure_a_slice_over_three_generations_made_by_actions(chain: Chain) -> Result<(), Error> {
    let mut b = Bench::new(chain);
    let people: Vec<AccountNumber> = ["alice", "bob", "carol", "dave"]
        .into_iter()
        .map(|n| b.account(n))
        .collect();
    let (alice, bob, carol, dave) = (people[0], people[1], people[2], people[3]);
    let (base, quote) = (b.token(4, true), b.token(4, true));
    for account in &people {
        b.fund(*account, base, 1 << 48);
        b.fund(*account, quote, 1 << 48);
    }
    crate::Wrapper::push_from(&b.chain, EX)
        .setParams(
            0,
            MarginParams {
                exitRatePpm: 160_000,
                ..MarginParams::DEFAULTS
            },
        )
        .get()?;
    crate::Wrapper::push_from(&b.chain, EX)
        .setOpen(part::QUEUE)
        .get()?;
    bill(&b.chain, &people)?;

    // The vector's ten steps, in ONE block (a block between them would make a slice of its own).
    b.chain.finish_block();
    b.chain.set_auto_block_start(false);
    b.chain.start_block();
    let none = || Pair { base: 0, quote: 0 };
    let (k44, k43) = (1u64 << 44, 1u64 << 43);
    let market = ex(&b, alice)
        .createMarket(base, quote, 2 * k44, 2 * k44, 1000)
        .get()?;
    for account in [bob, carol, dave] {
        ex(&b, account).enterPool(market, k44, k44, 0).get()?;
    }
    ex(&b, alice).exitPool(market, k44, none()).get()?;
    ex(&b, alice)
        .enterPool(market, k44 - 256, k44 - 256, 0)
        .get()?;
    ex(&b, bob).exitPool(market, k43, none()).get()?;
    ex(&b, carol).exitPool(market, k43, none()).get()?;
    // (`atLeast` 1: the same bytes as her first entry would be the same transaction.)
    ex(&b, carol).enterPool(market, k44, k44, 1).get()?;
    ex(&b, dave).exitPool(market, k44, none()).get()?;
    b.chain.finish_block();
    let q = b.queue(market).expect("the queue's row");
    assert_eq!(
        q.live,
        vec![1, 2, 3],
        "the set-up did not leave three live generations"
    );
    println!(
        "MEASURE (three generations made by actions: waiting {:?})",
        b.qgens(market).iter().map(|g| g.qr).collect::<Vec<_>>()
    );

    b.chain
        .start_block_after(MicroSeconds::from_ticks(600_000_000));
    let said = measured(
        &b,
        "poke: C1 with a slice over 3 live generations made by actions",
        alice,
        || ex(&b, alice).poke(market).trace,
    );
    assert_eq!(
        said, 5,
        "the slice over three generations said {said} events"
    );
    for (who, name) in [
        (alice, "alice"),
        (bob, "bob"),
        (carol, "carol"),
        (dave, "dave"),
    ] {
        let left = b.exit(who, market).is_some();
        measured(
            &b,
            &format!("claimExit of {name} after that slice"),
            who,
            || ex(&b, who).claimExit(market).trace,
        );
        println!(
            "MEASURE (that claim: the row was there {left}, is there {})",
            b.exit(who, market).is_some()
        );
    }
    Ok(())
}
