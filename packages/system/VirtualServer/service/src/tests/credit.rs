//! Prepaid credit (gofractally/psibase#2408): fuel is a figure in this
//! service's own table, charged for every transaction with no call into
//! the token service; what is bought waits in the payer's fuel escrow and
//! is taken whole when it is needed.
//!
//! What a transaction did to the token service is read here from its
//! trace, which the tester keeps. Nothing in the service depends on a
//! trace: a payer learns its cost from an event.

use super::helpers::{
    assert_error, billing_events, buy_fuel, called_in, credit_of, credit_row, credit_row_bytes,
    enable_billing, escrow_balance, initial_setup, own_balance, refused_at, send, system_writes,
    token_calls, Tokens2, FEES,
};
use super::query::{get_billed_history, get_user_resources, query};
use crate::tables::tables::{CapacityPricingTable, CreditTable, FeesOwedTable};
use crate::Wrapper;
use psibase::services::token_types::{Quantity, TID};
use psibase::services::tokens2::Address;
use psibase::services::virtual_server::{fuel_address, BILLING_HISTORY, BILLING_QUIET};
use psibase::{
    account, tester::PRODUCER_ACCOUNT, AccountNumber, ActionTrace, Chain, DbId, InnerTraceEnum,
    Push, RunMode, ServiceWrapper, Table, TransactionTrace,
};

const REFUSED: &str = "has insufficient resource balance";

/// The floor: the credit under which a payer's escrow is looked at before
/// its transaction runs.
fn floor(chain: &Chain) -> u64 {
    #[derive(serde::Deserialize)]
    struct Config {
        floor: u64,
    }
    query::<Config>(chain, Wrapper::SERVICE, "getBillingConfig", "query { getBillingConfig { floor } }")
        .unwrap()
        .floor
}

/// The service sets the settings of prepaid credit (as itself: a
/// transaction the producers stage).
fn set_params(chain: &Chain, floor: u64, history_price: u64, quiet_discount_ppm: u32) {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_billing_params(floor.into(), history_price.into(), quiet_discount_ppm)
        .get()
        .unwrap();
}

/// The fees owed to `receiver`, asked as the receiver, as a read.
fn fees_owed(chain: &Chain, receiver: AccountNumber) -> u64 {
    psio::from_pssz::<Quantity>(
        &chain
            .run_action(RunMode::RPC, false, Wrapper::pack_from(receiver).get_fees_owed(receiver))
            .action_traces[0]
            .raw_retval,
    )
    .unwrap()
    .value
}

/// THE SERVICE HOLDS WHAT IT OWES, to the unit: every token in its own
/// balance is some payer's unspent credit, a relay's collateral, or a fee
/// owed and not yet paid out. Taking an escrow adds the same amount to the
/// balance and to a credit; settling a transaction moves a figure from a
/// credit to the other two and no token.
pub(super) fn holds_what_it_owes(chain: &Chain, token: TID) -> bool {
    let held = own_balance(chain, token, Wrapper::SERVICE);
    let credits: u64 = (&chain.open::<_, CreditTable>().get_index_pk())
        .into_iter()
        .map(|row| row.credit)
        .sum();
    let collateral: u64 = (&chain.open::<_, CapacityPricingTable>().get_index_pk())
        .into_iter()
        .map(|row| row.collateral)
        .sum();
    let fees: u64 = (&chain.open::<_, FeesOwedTable>().get_index_pk())
        .into_iter()
        .map(|row| row.amount)
        .sum();
    if held != credits + collateral + fees {
        println!("the service holds {held}: credits {credits}, collateral {collateral}, fees owed {fees}");
    }
    held == credits + collateral + fees
}

/// The `useDiskSys` notifications of a transaction that came after it was
/// settled (`finishTx`), each with the account it was attributed to.
fn writes_after_settlement(trace: &TransactionTrace) -> Vec<(AccountNumber, i64)> {
    fn walk(atrace: &ActionTrace, settled: &mut bool, writes: &mut Vec<(AccountNumber, i64)>) {
        let action = &atrace.action;
        if action.service == Wrapper::SERVICE {
            if action.method == psibase::MethodNumber::from("finishTx") {
                // What settlement itself writes is inside it; what follows
                // is after it.
                for inner in &atrace.inner_traces {
                    if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                        walk(child, settled, writes);
                    }
                }
                *settled = true;
                return;
            }
            if *settled && action.method == psibase::MethodNumber::from("useDiskSys") {
                let args =
                    psio::from_pssz::<crate::action_structs::useDiskSys>(&action.rawData).unwrap();
                writes.push((args.user, args.amount_bytes));
            }
        }
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, settled, writes);
            }
        }
    }
    let (mut settled, mut writes) = (false, Vec::new());
    for atrace in &trace.action_traces {
        walk(atrace, &mut settled, &mut writes);
    }
    assert!(settled, "the transaction was not settled");
    writes
}

/// How many times a transaction was settled.
fn settlements(trace: &TransactionTrace) -> usize {
    fn walk(atrace: &ActionTrace) -> usize {
        let action = &atrace.action;
        let own = (action.service == Wrapper::SERVICE
            && action.method == psibase::MethodNumber::from("finishTx")) as usize;
        own + atrace
            .inner_traces
            .iter()
            .map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(child) => walk(child),
                _ => 0,
            })
            .sum::<usize>()
    }
    trace.action_traces.iter().map(walk).sum()
}

// MANY TRANSACTIONS, ONE ENTRY INTO THE TOKEN SERVICE. The first
// transaction of a payer takes its escrow, whole, in one transfer; every
// one after it is charged to the credit that made, and billing does not
// call the token service at all.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn many_transactions_enter_the_token_service_once(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let bought = 1_000_0000u64;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, bought).get()?;
    let auth = chain.login(alice, Wrapper::SERVICE)?;
    let fuel = fuel_address(alice, None);

    // Bought, and not yet touched: it waits in her escrow, and she has no
    // credit row. What she has is told as both.
    assert!(credit_row(&chain, alice, None).is_none());
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), bought);
    let has = get_user_resources(&chain, alice, &auth)?;
    assert_eq!(
        (has.credit.quantity.value, has.escrow.quantity.value, has.balance.quantity.value),
        (0, bought, bought)
    );

    // Her first transaction: the escrow is taken whole, in one transfer.
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let first = send(&chain, token, alice, bob, 1);
    first.get()?;
    assert_eq!(token_calls(&first.trace), vec!["transfer".to_string()]);
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
    assert_eq!(own_balance(&chain, token, Wrapper::SERVICE), held + bought);
    let row = credit_row(&chain, alice, None).expect("her credit row");
    assert!(row.credit < bought && row.credit > bought - bought / 10, "{}", row.credit);
    // The row is the system account's: the one thing that transaction
    // wrote on it.
    assert_eq!(system_writes(&first.trace), vec![credit_row_bytes(&chain, &row)]);
    println!("a credit row: {} bytes", credit_row_bytes(&chain, &row));
    let has = get_user_resources(&chain, alice, &auth)?;
    assert_eq!((has.credit.quantity.value, has.escrow.quantity.value), (row.credit, 0));

    // Fifty more: billing does not call the token service once. No token
    // moves for them: the service's balance is what it was, and each
    // lowers her credit.
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let mut credit = row.credit;
    for i in 0..50 {
        let sent = send(&chain, token, alice, bob, 1);
        sent.get()?;
        assert_eq!(token_calls(&sent.trace), Vec::<String>::new(), "transaction {i}");
        assert_eq!(system_writes(&sent.trace), Vec::<i64>::new(), "transaction {i}");
        let now = credit_of(&chain, alice, None);
        assert!(now < credit, "transaction {i} cost nothing");
        credit = now;
        if i % 10 == 9 {
            chain.finish_block();
        }
    }
    assert_eq!(own_balance(&chain, token, Wrapper::SERVICE), held);
    assert_eq!(escrow_balance(&chain, token, fuel), 0);
    // One row for her, whatever she did: nothing is kept per transaction.
    let rows = (&chain.open::<_, CreditTable>().get_index_pk())
        .into_iter()
        .filter(|row| row.account == alice)
        .count();
    assert_eq!(rows, 1);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// WHAT IS BOUGHT WAITS IN THE ESCROW while the credit is at or above the
// floor, through any number of transactions, and is taken whole, before
// the transaction runs, by the first one that starts with the credit under
// the floor.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_purchase_waits_in_the_escrow_until_the_credit_is_under_the_floor(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let floor = floor(&chain);
    assert!(floor > 0);
    let auth = chain.login(alice, Wrapper::SERVICE)?;
    let fuel = fuel_address(alice, None);

    // A credit of three floors, and then a purchase that waits.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 3 * floor).get()?;
    send(&chain, token, alice, bob, 1).get()?;
    let waiting = 7 * floor + 3;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, waiting).get()?;

    let mut credit = credit_of(&chain, alice, None);
    let mut waited = 0;
    loop {
        assert!(waited < 500, "her credit never went under the floor");
        let sent = send(&chain, token, alice, bob, 1);
        sent.get()?;
        let now = credit_of(&chain, alice, None);
        if credit >= floor {
            // At or above the floor when it started: the token service is
            // not entered, and the purchase still waits. She has both.
            assert_eq!(token_calls(&sent.trace), Vec::<String>::new());
            assert_eq!(escrow_balance(&chain, token, fuel.clone()), waiting);
            assert!(now < credit);
            let has = get_user_resources(&chain, alice, &auth)?;
            assert_eq!(
                (has.credit.quantity.value, has.escrow.quantity.value, has.balance.quantity.value),
                (now, waiting, now + waiting)
            );
            credit = now;
            waited += 1;
            continue;
        }
        // Under it: all of the escrow, in one transfer, and into her
        // credit, which the same transaction is then charged to.
        assert_eq!(token_calls(&sent.trace), vec!["transfer".to_string()]);
        assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
        assert!(now > credit && now < credit + waiting, "{credit} then {now}");
        // Her row was there: nothing is written on the system account.
        assert_eq!(system_writes(&sent.trace), Vec::<i64>::new());
        break;
    }
    println!("the purchase waited through {waited} transactions (floor {floor})");
    assert!(waited >= 1, "the credit was never at or above the floor");
    // And from there on, nothing again.
    let sent = send(&chain, token, alice, bob, 1);
    sent.get()?;
    assert_eq!(token_calls(&sent.trace), Vec::<String>::new());
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// WITH NO FLOOR, THE ESCROW IS TAKEN EXACTLY WHEN THE CREDIT RUNS OUT: by
// the transaction that costs more than the credit that is left, and by no
// transaction before it. And when the escrow is empty too, the transaction
// is refused, whole.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_escrow_is_taken_exactly_when_the_credit_runs_out(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let default_floor = floor(&chain);
    set_params(&chain, 0, 0, 0);
    assert_eq!(floor(&chain), 0);
    let fuel = fuel_address(alice, None);

    // What a transfer costs her, found with plenty: the second of two (the
    // first makes rows the later ones only rewrite).
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 100 * default_floor).get()?;
    send(&chain, token, bob, alice, 1).get()?;
    let before = credit_of(&chain, bob, None);
    send(&chain, token, bob, alice, 1).get()?;
    let cost = before - credit_of(&chain, bob, None);
    println!("a transfer costs about {cost}");

    // Alice: a credit of about three and a half transfers, and as much
    // again waiting.
    let part = cost * 7 / 2;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, part).get()?;
    let first = send(&chain, token, alice, bob, 1);
    first.get()?;
    // (She had no credit at all: that is a credit that has run out.)
    assert_eq!(token_calls(&first.trace), vec!["transfer".to_string()]);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, part).get()?;

    let (mut taken, mut sent_on_credit, mut refused) = (0, 0, false);
    let mut credit = credit_of(&chain, alice, None);
    for _ in 0..40 {
        let waiting = escrow_balance(&chain, token, fuel.clone());
        let sent = send(&chain, token, alice, bob, 1);
        if let Some(error) = sent.trace.error_text() {
            // NOTHING LEFT: no credit that covers it and nothing waiting.
            assert!(error.contains(REFUSED), "{error}");
            assert_eq!(waiting, 0, "refused with {waiting} waiting in her escrow");
            assert!(credit < 2 * cost, "refused with a credit of {credit}");
            // Refused whole: not a unit of her credit went.
            assert_eq!(credit_of(&chain, alice, None), credit);
            assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
            refused = true;
            break;
        }
        let now = credit_of(&chain, alice, None);
        let calls = token_calls(&sent.trace);
        if calls.is_empty() {
            // Paid from the credit alone, which covered it; what waits is
            // not touched.
            assert!(now < credit);
            assert_eq!(escrow_balance(&chain, token, fuel.clone()), waiting);
            sent_on_credit += 1;
        } else {
            // The credit did not cover this one: it cost more than was
            // left. All that waited was taken, once.
            assert_eq!(calls, vec!["transfer".to_string()]);
            assert!(waiting > 0);
            assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
            let charged = credit + waiting - now;
            assert!(charged > credit, "taken with a credit of {credit} for a cost of {charged}");
            taken += 1;
        }
        credit = now;
    }
    println!("{sent_on_credit} transfers on credit alone, the escrow taken {taken} time(s)");
    assert_eq!(taken, 1, "the escrow was taken {taken} times");
    assert!(sent_on_credit >= 3, "{sent_on_credit}");
    assert!(refused, "she never ran out");

    // A purchase, and she transacts again.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 10 * cost).get()?;
    send(&chain, token, alice, bob, 1).get()?;
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// AN ACCOUNT WITH NOTHING is refused before its transaction runs, and
// leaves nothing behind: no credit row.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_transaction_nothing_can_pay_for_is_refused(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let refused = send(&chain, token, alice, bob, 1);
    assert_eq!(refused_at(&refused.trace), "usenetsys");
    assert_error(refused, "alice has insufficient resource balance");
    assert!(credit_row(&chain, alice, None).is_none());

    // One unit: taken, and not enough. Refused whole: the unit is back in
    // her escrow and she has no row.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1).get()?;
    assert_error(send(&chain, token, alice, bob, 1), "alice has insufficient resource balance");
    assert_eq!(escrow_balance(&chain, token, fuel_address(alice, None)), 1);
    assert!(credit_row(&chain, alice, None).is_none());

    // Disk is charged while services run, where no escrow can be looked
    // at: a write she cannot pay for is refused when the transaction is
    // settled.
    let floor = floor(&chain);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, floor).get()?;
    let big = chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, psibase::services::transact::SERVICE)
        .useDiskSys(alice, DbId::Service, 1_000_000_000);
    assert_eq!(refused_at(&big.trace), "finishtx");
    assert_error(big, "alice has insufficient resource balance");
    assert_eq!(escrow_balance(&chain, token, fuel_address(alice, None)), floor + 1);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// HOW A PAYER LEARNS WHAT A TRANSACTION COST: a UI event to the payer
// alone for every transaction, with the cost and the credit that remains.
// Nothing is kept unless the account asked for it: then a history event
// as well, which it pays for. An account may ask for no event at all.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_payer_is_told_what_each_transaction_cost(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 1_000_0000).get()?;
    let auth_alice = chain.login(alice, Wrapper::SERVICE)?;
    let auth_bob = chain.login(bob, Wrapper::SERVICE)?;
    send(&chain, token, alice, bob, 1).get()?;
    send(&chain, token, bob, alice, 1).get()?;
    billing_events(&chain);

    // BY DEFAULT: one UI event for each transaction, to its payer and
    // nobody else, and it says what the credit row says. No history event.
    let mut credit = credit_of(&chain, alice, None);
    for _ in 0..3 {
        let sent = send(&chain, token, alice, bob, 1);
        sent.get()?;
        let events = billing_events(&chain);
        assert_eq!(events.history, 0, "a history event nobody asked for");
        assert_eq!(events.ui.len(), 1);
        let (readers, told) = &events.ui[0];
        assert_eq!(readers, &vec![alice]);
        let now = credit_of(&chain, alice, None);
        assert_eq!(told.account, alice);
        assert!(!told.reserve);
        assert_eq!(told.credit, now);
        assert_eq!(told.cost, (credit - now) as i64);
        assert!(told.cost > 0 && told.net_bytes > 0 && told.cpu_ns > 0);
        // A transfer between rows that exist writes the transaction's
        // record and nothing else.
        assert_eq!(told.disk_bytes, 92);
        // What each resource cost, and nothing besides.
        assert!(told.net_cost > 0 && told.cpu_cost > 0 && told.disk_cost > 0);
        assert_eq!(told.cost, (told.net_cost + told.cpu_cost) as i64 + told.disk_cost);
        credit = now;
    }
    assert_eq!(get_user_resources(&chain, alice, &auth_alice)?.billingEvents, 0);
    assert!(get_billed_history(&chain, alice, &auth_alice).is_empty());

    // A transaction that frees a row is refunded for it: its storage is
    // told as what it wrote less what it freed.
    let buffer = crate::tables::tables::BufferConfig { threshold_percent: 0, capacity: 0 };
    Wrapper::push_from(&chain, alice).conf_buffer(Some(buffer)).get()?;
    let wrote = billing_events(&chain).ui[0].1;
    assert!(wrote.disk_bytes > 92, "{wrote:?}");
    Wrapper::push_from(&chain, alice).conf_buffer(None).get()?;
    let freed = billing_events(&chain).ui[0].1;
    assert_eq!(freed.disk_bytes, 2 * 92 - wrote.disk_bytes, "{freed:?}");
    assert!(freed.disk_cost < wrote.disk_cost);
    // An account refunded more than it is charged is told a negative cost,
    // and its credit grows. (The node's notice of freed bytes, sent here by
    // a transaction of the producer's: alice is told of her part of it.)
    let credit = credit_of(&chain, alice, None);
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, psibase::services::transact::SERVICE)
        .useDiskSys(alice, DbId::Service, -400)
        .get()?;
    let events = billing_events(&chain);
    let told = events.ui.iter().find(|(readers, _)| readers == &vec![alice]).expect("alice's").1;
    assert!(events.ui.iter().any(|(readers, _)| readers == &vec![PRODUCER_ACCOUNT]));
    assert_eq!(told.disk_bytes, -400);
    assert!(told.cost < 0 && told.cost == told.disk_cost, "{told:?}");
    assert_eq!(credit_of(&chain, alice, None), credit + told.cost.unsigned_abs());
    assert_eq!(told.credit, credit_of(&chain, alice, None));

    // ALICE HAS HER BILLING KEPT. From her next transaction on, each has
    // a history event too, with the same figures, read back through the
    // query. Bob's are not kept.
    assert_error(Wrapper::push_from(&chain, alice).set_billing_events(3), "billing events");
    assert_error(
        Wrapper::push_from(&chain, alice).set_billing_events(BILLING_HISTORY | BILLING_QUIET),
        "billing events",
    );
    Wrapper::push_from(&chain, alice).set_billing_events(BILLING_HISTORY).get()?;
    assert_eq!(get_user_resources(&chain, alice, &auth_alice)?.billingEvents, BILLING_HISTORY);
    // (The transaction that turned it on is the first to be kept.)
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (1, 1));
    let mut told = vec![events.ui[0].1];
    for _ in 0..2 {
        send(&chain, token, alice, bob, 1).get()?;
        send(&chain, token, bob, alice, 1).get()?;
        let events = billing_events(&chain);
        assert_eq!(events.history, 1, "one for alice's and none for bob's");
        assert_eq!(events.ui.len(), 2);
        assert_eq!(events.ui[0].0, vec![alice]);
        assert_eq!(events.ui[1].0, vec![bob]);
        told.push(events.ui[0].1);
    }
    let kept = get_billed_history(&chain, alice, &auth_alice);
    assert_eq!(kept.len(), told.len());
    for (record, event) in kept.iter().zip(&told) {
        assert_eq!(record.account, alice.to_string());
        assert_eq!(record.reserve, event.reserve);
        assert_eq!(record.netBytes, event.net_bytes);
        assert_eq!(record.cpuMs, event.cpu_ns.div_ceil(1_000_000));
        assert_eq!(record.diskBytes, event.disk_bytes);
        // The costs as decimals of the billing token (4 places here).
        let decimal = |units: i64| format!("{}{}.{:04}", if units < 0 { "-" } else { "" }, units.unsigned_abs() / 10_000, units.unsigned_abs() % 10_000);
        assert_eq!(record.netCost, decimal(event.net_cost as i64));
        assert_eq!(record.cpuCost, decimal(event.cpu_cost as i64));
        assert_eq!(record.diskCost, decimal(event.disk_cost));
        assert_eq!(record.cost, decimal(event.cost));
        assert_eq!(record.costUnits, event.cost.to_string());
        assert_eq!(record.creditUnits, event.credit.to_string());
    }
    assert!(get_billed_history(&chain, bob, &auth_bob).is_empty());
    // Hers is told to her alone.
    assert!(
        chain
            .graphql_auth::<serde_json::Value>(
                Wrapper::SERVICE,
                &format!(r#"query {{ billedHistory(account: "{alice}", last: 5) {{ edges {{ node {{ costUnits }} }} }} }}"#),
                &auth_bob,
            )
            .map(|v| !v["errors"].is_null())
            .unwrap_or(true),
        "bob read alice's billing"
    );

    // THE RECORD HAS A PRICE, known in advance and part of the cost it
    // reports; it is the fee receiver's. Set far above what a transfer
    // costs, so that it shows.
    let plain = told.last().unwrap().cost as u64;
    let price = 50 * plain;
    set_params(&chain, floor(&chain), price, 0);
    billing_events(&chain);
    let owed = fees_owed(&chain, FEES);
    send(&chain, token, alice, bob, 1).get()?;
    let with_record = billing_events(&chain).ui[0].1.cost as u64;
    assert!(with_record >= price && with_record < price + 2 * plain, "{with_record} for a record of {price}");
    assert!(fees_owed(&chain, FEES) >= owed + price);
    // Bob, whose billing is not kept, pays what he paid.
    send(&chain, token, bob, alice, 1).get()?;
    let without = billing_events(&chain).ui[0].1.cost as u64;
    assert!(without < 2 * plain, "{without}");

    // ALICE ASKS FOR NO EVENT AT ALL: none of either kind. Her credit is
    // charged all the same.
    Wrapper::push_from(&chain, alice).set_billing_events(BILLING_QUIET).get()?;
    billing_events(&chain);
    let credit = credit_of(&chain, alice, None);
    send(&chain, token, alice, bob, 1).get()?;
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (0, 0));
    let quiet_cost = credit - credit_of(&chain, alice, None);
    assert!(quiet_cost > 0 && quiet_cost < 2 * plain);

    // THE DISCOUNT for it is a setting, none unless set. Set to all of
    // the bandwidth and CPU charge: her transaction then costs her its disk
    // alone, and the fee receiver is owed nothing more for it.
    let owed = fees_owed(&chain, FEES);
    send(&chain, token, alice, bob, 1).get()?;
    assert!(fees_owed(&chain, FEES) > owed, "with no discount set the fees are owed");
    set_params(&chain, floor(&chain), price, 1_000_000);
    let owed = fees_owed(&chain, FEES);
    let credit = credit_of(&chain, alice, None);
    send(&chain, token, alice, bob, 1).get()?;
    assert_eq!(fees_owed(&chain, FEES), owed);
    let discounted = credit - credit_of(&chain, alice, None);
    assert!(discounted > 0 && discounted < quiet_cost, "{discounted} against {quiet_cost}");
    // Bob gave nothing up and gets nothing off.
    let owed = fees_owed(&chain, FEES);
    send(&chain, token, bob, alice, 1).get()?;
    assert!(fees_owed(&chain, FEES) > owed);
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .set_billing_params(0u64.into(), 0u64.into(), 1_000_001),
        "parts per million",
    );
    assert_error(
        Wrapper::push_from(&chain, alice).set_billing_params(0u64.into(), 0u64.into(), 0),
        "Unauthorized",
    );

    // Back to the default: told again.
    billing_events(&chain);
    Wrapper::push_from(&chain, alice).set_billing_events(0).get()?;
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (1, 0));
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// AN ACCOUNT THAT HAS NEVER BEEN BILLED may choose its events: the choice
// makes its credit row, on its own account like any row it writes (here
// the transaction is paid by the escrow that is taken first).
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_choice_of_events_is_kept_in_the_credit_row(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    // Billing off: nobody is charged, and the choice is still kept.
    Wrapper::push(&chain).init().get()?;
    chain.finish_block();
    Wrapper::push_from(&chain, alice).set_billing_events(BILLING_HISTORY).get()?;
    let row = credit_row(&chain, alice, None).expect("the row");
    assert_eq!((row.credit, row.events), (0, BILLING_HISTORY));
    // Taking her escrow later keeps it.
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(FEES, token)
        .get()?;
    send(&chain, token, alice, PRODUCER_ACCOUNT, 60_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, 10_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing()
        .get()?;
    billing_events(&chain);
    let sent = send(&chain, token, alice, account!("bob"), 1);
    sent.get()?;
    // (Her row was there: taking her escrow wrote nothing on the system
    // account.)
    assert_eq!(system_writes(&sent.trace), Vec::<i64>::new());
    let row = credit_row(&chain, alice, None).unwrap();
    assert!(row.credit > 0);
    assert_eq!(row.events, BILLING_HISTORY);
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (1, 1));
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// A NAMED RESERVE HAS A CREDIT OF ITS OWN. The first transaction billed
// to it takes its escrow whole; the account's main credit is not charged
// for what is billed to the reserve; and closing the reserve moves what is
// left of it, credit and escrow, into the main credit.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_named_reserve_has_a_credit_of_its_own(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    send(&chain, token, alice, bob, 1).get()?;
    let games = fuel_address(alice, Some("games"));
    let pay_in = |amount: u64| {
        Tokens2::push_from(&chain, PRODUCER_ACCOUNT)
            .transfer(token, Address::own(PRODUCER_ACCOUNT), games.clone(), amount.into(), "".into(), vec![], 0, 0)
            .get()
    };
    pay_in(500_0000)?;
    billing_events(&chain);

    // Billed to the reserve from her first action on: the bytes of the
    // transaction are her main credit's, the rest the reserve's.
    let main = credit_of(&chain, alice, None);
    let billed = Wrapper::push_from(&chain, alice).bill_to_sub("games".to_string());
    billed.get()?;
    assert_eq!(token_calls(&billed.trace), vec!["transfer".to_string()]);
    assert_eq!(escrow_balance(&chain, token, games.clone()), 0);
    let reserve = credit_of(&chain, alice, Some("games"));
    assert!(reserve > 0 && reserve < 500_0000);
    let main_now = credit_of(&chain, alice, None);
    assert!(main_now < main);
    // She is told of both, each with its own credit.
    let events = billing_events(&chain);
    assert_eq!(events.ui.len(), 2);
    let of_main = events.ui.iter().find(|(_, e)| !e.reserve).expect("the main credit's").1;
    let of_reserve = events.ui.iter().find(|(_, e)| e.reserve).expect("the reserve's").1;
    assert_eq!((of_main.account, of_main.credit), (alice, main_now));
    assert_eq!((of_reserve.account, of_reserve.credit), (alice, reserve));
    assert_eq!(of_main.cost as u64, main - main_now);
    assert_eq!(of_reserve.cost as u64, 500_0000 - reserve);
    assert!(of_main.net_bytes > 0 && of_reserve.net_bytes == 0 && of_reserve.cpu_ns > 0);

    // More is paid in; a second transaction billed to it has credit
    // enough, and the token service is not entered.
    pay_in(300_0000)?;
    let again = Wrapper::push_from(&chain, alice).bill_to_sub("games".to_string());
    again.get()?;
    assert_eq!(token_calls(&again.trace), Vec::<String>::new());
    assert_eq!(escrow_balance(&chain, token, games.clone()), 300_0000);
    let reserve = credit_of(&chain, alice, Some("games"));

    // Closed: the credit and what waited go to her main credit, and the
    // reserve's rows are gone.
    billing_events(&chain);
    let main = credit_of(&chain, alice, None);
    let closing = Wrapper::push_from(&chain, alice).del_res_sub("games".to_string());
    closing.get()?;
    assert_eq!(token_calls(&closing.trace), vec!["transfer".to_string()]);
    assert!(credit_row(&chain, alice, Some("games")).is_none());
    assert_eq!(escrow_balance(&chain, token, games.clone()), 0);
    let main_now = credit_of(&chain, alice, None);
    let moved = reserve + 300_0000;
    assert!(main_now > main && main_now < main + moved, "{main} then {main_now}, moved {moved}");
    // She is told what closing it cost her; what was moved is not a cost.
    let events = billing_events(&chain);
    assert_eq!(events.ui.len(), 1);
    let told = events.ui[0].1;
    assert_eq!((told.account, told.reserve, told.credit), (alice, false, main_now));
    assert_eq!(main + moved - main_now, told.cost as u64);

    // A reserve nobody has paid into is billed like any other that holds
    // too little.
    assert_error(
        Wrapper::push_from(&chain, alice).bill_to_sub("empty".to_string()),
        "alice.empty has insufficient resource balance",
    );
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// MERKLE EVENTS ON A NETWORK THAT BILLS DO NOT COME ROUND AGAIN
// (gofractally/psibase#2404, the system write of the merkle root). A
// merkle event grows the block's tree, which is stored after the
// transaction was settled; and billing's own transfer, taking an escrow
// its payer has a standing order on, emits one too, at the very end of a
// transaction, inside settlement. In every case the transaction is
// settled once, what is written after that is the system's, and nothing
// is billed to anybody after the accounts were closed.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_merkle_event_is_not_billed_after_settlement(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    // No floor: an escrow is taken only by the transaction that needs it.
    set_params(&chain, 0, 0, 0);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 1_000_0000).get()?;
    send(&chain, token, alice, bob, 1).get()?;
    send(&chain, token, bob, alice, 1).get()?;
    chain.finish_block();
    let after = |trace: &TransactionTrace| {
        assert_eq!(settlements(trace), 1);
        let writes = writes_after_settlement(trace);
        for (user, _) in &writes {
            assert_eq!(*user, AccountNumber::new(0), "billed to {user} after settlement: {writes:?}");
        }
        writes.iter().map(|(_, bytes)| *bytes).filter(|bytes| *bytes > 0).sum::<i64>()
    };

    // 1. The sender asks for a proof of its own transfer (flag 1): the
    //    tree's growth is written after settlement, on the system account.
    let proven = Tokens2::push_from(&chain, alice).transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        5.into(),
        "".into(),
        vec![],
        1,
        0,
    );
    proven.get()?;
    assert_eq!(token_calls(&proven.trace), Vec::<String>::new());
    let grown = after(&proven.trace);
    assert!(grown > 0 && grown <= 4096, "the tree grew by {grown} bytes");
    // Without one, nothing is written after settlement at all.
    let plain = send(&chain, token, alice, bob, 1);
    plain.get()?;
    assert_eq!(after(&plain.trace), 0);

    // 2. Bob has a standing order on his fuel escrow: every transfer out of
    //    it is proven. Billing takes it at the END of a transaction, inside
    //    settlement, when a charge made where no escrow can be looked at
    //    (disk) is more than his credit: the proof is emitted there.
    let fuel = fuel_address(bob, None);
    Tokens2::push_from(&chain, bob).setOrder(token, fuel.clone(), true, None).get()?;
    let credit = credit_of(&chain, bob, None);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 2 * credit).get()?;
    let disk = |bytes: u64| {
        psio::from_pssz::<Quantity>(
            &chain
                .run_action(RunMode::RPC, false, Wrapper::pack_from(bob).get_disk_cost(bytes))
                .action_traces[0]
                .raw_retval,
        )
        .unwrap()
        .value
    };
    // Bytes that cost more than his credit and less than his credit and
    // his escrow together.
    let mut bytes = 1u64;
    while disk(bytes) <= credit + credit / 4 {
        bytes *= 2;
    }
    assert!(disk(bytes) < 3 * credit - credit / 4, "{} for {bytes} bytes, credit {credit}", disk(bytes));
    let charged = chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, psibase::services::transact::SERVICE)
        .useDiskSys(bob, DbId::Service, bytes as i64);
    charged.get()?;
    // Taken inside settlement, in one transfer...
    assert_eq!(token_calls(&charged.trace), vec!["transfer".to_string()]);
    assert_eq!(called_in(&charged.trace, "finishtx", "transfer"), 1);
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
    let left = credit_of(&chain, bob, None);
    assert!(left < 3 * credit && left > 0);
    // ... which was proven: the tree grew, after settlement, on the
    // system account, and the transaction was settled once.
    let grown = after(&charged.trace);
    assert!(grown > 0 && grown <= 4096, "the tree grew by {grown} bytes");

    // 3. The same before a transaction runs: with the floor above his
    //    credit, his next transaction takes what was bought first.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 100).get()?;
    set_params(&chain, u64::MAX, 0, 0);
    let sent = send(&chain, token, bob, alice, 1);
    sent.get()?;
    assert_eq!(token_calls(&sent.trace), vec!["transfer".to_string()]);
    let grown = after(&sent.trace);
    assert!(grown > 0 && grown <= 4096, "the tree grew by {grown} bytes");
    // And with nothing bought, the escrow is looked at and nothing moves.
    let sent = send(&chain, token, bob, alice, 1);
    sent.get()?;
    assert_eq!(token_calls(&sent.trace), Vec::<String>::new());
    assert_eq!(after(&sent.trace), 0);
    Ok(())
}
