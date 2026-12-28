//! Fuel (gofractally/psibase#2408; the design book's "Fuel"): a number in
//! the account's row of this service, charged for every transaction with
//! no call into the token service; what is paid for it waits in the
//! payer's fuel escrow and is taken whole at a refill.
//!
//! What a transaction did to the token service is read here from its
//! trace, which the tester keeps. Nothing in the service depends on a
//! trace: a payer learns its cost from an event.

use super::helpers::{
    account_row, account_row_bytes, assert_error, at_settlement, billing_events, block_cpu_cost,
    buy_fuel, called_in, credit_of, enable_billing, escrow_balance, initial_setup, own_balance,
    records, refused_at, reserve_row, send, system_writes, token_calls, Tokens, FEES,
};
use super::query::{get_billed_history, get_user_resources};
use crate::tables::tables::{CapacityPricingTable, CreditTable, DiskAccountTable, FeesOwedTable};
use crate::Wrapper;
use psibase::services::token_types::{Quantity, TID};
use psibase::services::tokens::Address;
use psibase::services::virtual_server::{fuel_address, BILLING_HISTORY, BILLING_QUIET};
use psibase::{
    account, tester::PRODUCER_ACCOUNT, AccountNumber, ActionTrace, Chain, InnerTraceEnum, Push,
    RunMode, ServiceWrapper, Table, TransactionTrace,
};

/// The service sets the settings of billing events (as itself: a
/// transaction the producers stage).
fn set_params(chain: &Chain, history_price: u64, quiet_discount_ppm: u32) {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_billing_params(history_price.into(), quiet_discount_ppm)
        .get()
        .unwrap();
}

/// The fees owed to `receiver`, asked as the receiver, as a read.
fn fees_owed(chain: &Chain, receiver: AccountNumber) -> u64 {
    psio::from_pssz::<Quantity>(
        &chain
            .run_action(
                RunMode::RPC,
                false,
                Wrapper::pack_from(receiver).get_fees_owed(receiver),
            )
            .action_traces[0]
            .raw_retval,
    )
    .unwrap()
    .value
}

/// THE SERVICE HOLDS WHAT IT OWES, to the unit (the design book's "Fuel":
/// "what backs it"): every token in its own balance is some account's
/// fuel, a named reserve's fuel, the disk curve's collateral, a fee
/// owed and not yet paid over, or commission due to an inviter. A refill adds the same amount to the
/// balance and to a fuel; settling a transaction moves a figure from a
/// fuel to the other two and no token.
pub(super) fn holds_what_it_owes(chain: &Chain, token: TID) -> bool {
    let held = own_balance(chain, token, Wrapper::SERVICE);
    let fuel: u64 = (&chain.open::<_, DiskAccountTable>().get_index_pk())
        .into_iter()
        .map(|row| row.fuel)
        .sum();
    let reserves: u64 = (&chain.open::<_, CreditTable>().get_index_pk())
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
    // Commission due to inviters, counted in each payer's own row and
    // paid at the payer's next refill (the design book's "A commission
    // to the inviter": "what backs it").
    let commission: u64 = (&chain.open::<_, DiskAccountTable>().get_index_pk())
        .into_iter()
        .map(|row| row.commission)
        .sum();
    if held != fuel + reserves + collateral + fees + commission {
        println!("the service holds {held}: fuel {fuel}, reserves' fuel {reserves}, collateral {collateral}, fees owed {fees}, commission due {commission}");
    }
    held == fuel + reserves + collateral + fees + commission
}

/// Bytes of storage a payer with the fuel of these cases cannot pay for.
/// No more than that: a refusal for the price must not wait on the
/// writing (a transaction's time limit is on the clock; 64 MB, as this
/// was, is written in time on a fast machine only). Whoever uses it holds
/// its quoted price to more than the payer has (`cannot_be_paid_with`).
const BIG_WRITE: u64 = 1_000_000;

/// The service quotes [`BIG_WRITE`] at more than `fuel`.
fn cannot_be_paid_with(chain: &Chain, fuel: u64) {
    let reply: serde_json::Value = chain
        .graphql(
            Wrapper::SERVICE,
            &format!("query {{ diskCost(bytes: {BIG_WRITE}) }}"),
        )
        .unwrap();
    let quoted: u64 = reply["data"]["diskCost"]
        .as_str()
        .unwrap()
        .replace('.', "")
        .parse()
        .unwrap();
    assert!(quoted > fuel, "quoted {quoted}, fuel {fuel}");
}

/// How many times a transaction was settled.
fn settlements(trace: &TransactionTrace) -> usize {
    fn walk(atrace: &ActionTrace) -> usize {
        let action = &atrace.action;
        let own = (action.service == Wrapper::SERVICE
            && action.method == psibase::MethodNumber::from("endTransaction"))
            as usize;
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
    assert!(account_row(&chain, alice).is_none());
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), bought);
    let has = get_user_resources(&chain, alice, &auth)?;
    assert_eq!(
        (
            has.credit.quantity.value,
            has.escrow.quantity.value,
            has.balance.quantity.value
        ),
        (0, bought, bought)
    );

    // Her first transaction: the escrow is taken whole, in one transfer.
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let before = records(&chain);
    let first = send(&chain, token, alice, bob, 1);
    first.get()?;
    assert_eq!(token_calls(&first.trace), vec!["transfer".to_string()]);
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
    assert_eq!(own_balance(&chain, token, Wrapper::SERVICE), held + bought);
    let row = account_row(&chain, alice).expect("her row");
    assert!(
        row.fuel < bought && row.fuel > bought - bought / 10,
        "{}",
        row.fuel
    );
    // The row is the system account's: what that transaction wrote on
    // it, with the log entry of the one transfer that took the escrow.
    assert_eq!(
        system_writes(&before, &chain, &first.trace),
        vec![
            account_row_bytes(&chain, &row),
            super::helpers::TRANSFER_LOG
        ]
    );
    println!(
        "an account row: {} billed bytes ({} of value)",
        account_row_bytes(&chain, &row),
        psio::to_pssz(&row).len()
    );
    let has = get_user_resources(&chain, alice, &auth)?;
    assert_eq!(
        (has.credit.quantity.value, has.escrow.quantity.value),
        (row.fuel, 0)
    );

    // Fifty more: billing does not call the token service once. No token
    // moves for them: the service's balance is what it was, and each
    // lowers her credit.
    let held = own_balance(&chain, token, Wrapper::SERVICE);
    let mut credit = row.fuel;
    for i in 0..50 {
        let before = records(&chain);
        let sent = send(&chain, token, alice, bob, 1);
        sent.get()?;
        assert_eq!(
            token_calls(&sent.trace),
            Vec::<String>::new(),
            "transaction {i}"
        );
        assert_eq!(
            system_writes(&before, &chain, &sent.trace),
            Vec::<i64>::new(),
            "transaction {i}"
        );
        let now = credit_of(&chain, alice, None);
        assert!(now < credit, "transaction {i} cost nothing");
        credit = now;
        if i % 10 == 9 {
            chain.finish_block();
        }
    }
    assert_eq!(own_balance(&chain, token, Wrapper::SERVICE), held);
    assert_eq!(escrow_balance(&chain, token, fuel), 0);
    // One row for her, whatever she did (her fuel and her disk are the
    // one row): nothing is kept per transaction.
    let rows = (&chain.open::<_, CreditTable>().get_index_pk())
        .into_iter()
        .filter(|row| row.account == alice)
        .count();
    assert_eq!(rows, 0, "a row of fuel beside her account row");
    assert!(account_row(&chain, alice).is_some());
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// WHEN A REFILL HAPPENS (the design book's "Fuel"): at the start of a
// transaction, if the fuel affords less CPU than a block holds; at
// settlement, if it does not cover the charge; and at no other time is the
// escrow read. So what is paid for waits in the escrow through any number
// of transactions that the fuel covers, and is taken whole, once, by the
// first one that needs it.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_purchase_waits_in_the_escrow_until_the_fuel_needs_it(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let block = block_cpu_cost(&chain);
    assert!(block > 0);
    let auth = chain.login(alice, Wrapper::SERVICE)?;
    let fuel = fuel_address(alice, None);

    // What a transfer costs, found with plenty: the second of two (the
    // first makes rows the later ones only rewrite).
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 1_000_0000).get()?;
    send(&chain, token, bob, alice, 1).get()?;
    let before = credit_of(&chain, bob, None);
    send(&chain, token, bob, alice, 1).get()?;
    let cost = before - credit_of(&chain, bob, None);
    println!("a transfer costs about {cost}; a block's CPU costs {block}");

    // Alice: fuel for about six transfers, and then a purchase that waits.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, block + 7 * cost).get()?;
    let first = send(&chain, token, alice, bob, 1);
    first.get()?;
    // (She had no fuel at all: refilled before the transaction ran.)
    assert_eq!(called_in(&first.trace, "startTransaction", "transfer"), 1);
    let waiting = 50 * (block + cost) + 3;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, waiting).get()?;

    let mut credit = credit_of(&chain, alice, None);
    let (mut waited, mut at_start) = (0, false);
    loop {
        assert!(waited < 500, "her fuel never ran low");
        let before = records(&chain);
        let sent = send(&chain, token, alice, bob, 1);
        sent.get()?;
        let now = credit_of(&chain, alice, None);
        let calls = token_calls(&sent.trace);
        if calls.is_empty() {
            // The fuel afforded a block's CPU when it started and covered
            // the transaction: the token service is not entered, and the
            // purchase still waits. She has both.
            assert!(
                credit >= block,
                "not refilled at the start with a fuel of {credit}"
            );
            assert_eq!(escrow_balance(&chain, token, fuel.clone()), waiting);
            assert!(now < credit);
            let has = get_user_resources(&chain, alice, &auth)?;
            assert_eq!(
                (
                    has.credit.quantity.value,
                    has.escrow.quantity.value,
                    has.balance.quantity.value
                ),
                (now, waiting, now + waiting)
            );
            credit = now;
            waited += 1;
            continue;
        }
        // The first that needs it: all of the escrow, in one transfer,
        // into her fuel, which the same transaction is charged to.
        assert_eq!(calls, vec!["transfer".to_string()]);
        assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
        assert!(
            now > credit && now < credit + waiting,
            "{credit} then {now}"
        );
        if credit < block {
            // It afforded less CPU than a block holds: before the
            // transaction ran.
            assert_eq!(called_in(&sent.trace, "startTransaction", "transfer"), 1);
            at_start = true;
        } else {
            // It afforded that, and did not cover the transaction: when
            // it is settled (its size is charged there too).
            assert_eq!(called_in(&sent.trace, "endTransaction", "transfer"), 1);
            assert!(
                credit < 2 * cost,
                "refilled with a fuel of {credit} for a cost of {cost}"
            );
        }
        // Her row was there: nothing is written on the system account.
        assert_eq!(
            system_writes(&before, &chain, &sent.trace),
            Vec::<i64>::new()
        );
        break;
    }
    println!(
        "the purchase waited through {waited} transactions; taken {}",
        if at_start {
            "at the start"
        } else {
            "at settlement"
        }
    );
    assert!(
        waited >= 3,
        "the purchase waited through {waited} transactions only"
    );
    // And from there on, nothing again.
    let sent = send(&chain, token, alice, bob, 1);
    sent.get()?;
    assert_eq!(token_calls(&sent.trace), Vec::<String>::new());
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// A REFILL AT SETTLEMENT: a transaction that costs more than the fuel of
// an account whose fuel afforded a block's CPU when it started (so its
// escrow was not read then) is refilled when it is settled, in one
// transfer; and a refill at the start of every transaction of an account
// whose fuel is under that, which reads the escrow and moves nothing when
// nothing waits.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_transaction_that_outruns_the_fuel_is_refilled_at_settlement(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let block = block_cpu_cost(&chain);
    let fuel = fuel_address(alice, None);
    buy_fuel(
        &chain,
        token,
        PRODUCER_ACCOUNT,
        alice,
        100 * block + 1_000_0000,
    )
    .get()?;
    send(&chain, token, alice, bob, 1).get()?;
    let credit = credit_of(&chain, alice, None);
    assert!(credit >= block);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 2 * credit).get()?;
    let disk = |bytes: u64| {
        psio::from_pssz::<Quantity>(
            &chain
                .run_action(
                    RunMode::RPC,
                    false,
                    Wrapper::pack_from(alice).get_disk_cost(bytes),
                )
                .action_traces[0]
                .raw_retval,
        )
        .unwrap()
        .value
    };
    // Bytes that cost more than her fuel and less than her fuel and her
    // escrow together.
    let mut bytes = 1u64;
    while disk(bytes) <= credit + credit / 4 {
        bytes *= 2;
    }
    assert!(
        disk(bytes) < 3 * credit - credit / 4,
        "{} for {bytes} bytes, fuel {credit}",
        disk(bytes)
    );
    let charged = super::helpers::store(&chain, alice, 1, bytes.max(256));
    assert!(charged.error.is_none(), "{:?}", charged.error_text());
    assert_eq!(token_calls(&charged), vec!["transfer".to_string()]);
    assert_eq!(called_in(&charged, "endTransaction", "transfer"), 1);
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
    let left = credit_of(&chain, alice, None);
    assert!(left < 3 * credit && left > 0);
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// AN ACCOUNT WITH NOTHING is refused when its transaction is settled,
// and leaves nothing behind: no credit row. (Its size is charged at the
// end, with its time and its disk: the transaction has run by then,
// under the limit of an account with no fuel, and all of it is undone.
// While the size was charged in a call of its own, it was refused there,
// before its first action.)
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_transaction_nothing_can_pay_for_is_refused(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    enable_billing(&chain, token)?;
    let refused = send(&chain, token, alice, bob, 1);
    assert_eq!(refused_at(&refused.trace), at_settlement());
    assert_error(refused, "alice has insufficient resource balance");
    assert!(account_row(&chain, alice).is_none());

    // One unit: taken, and not enough. Refused whole: the unit is back in
    // her escrow and she has no row.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1).get()?;
    assert_error(
        send(&chain, token, alice, bob, 1),
        "alice has insufficient resource balance",
    );
    assert_eq!(escrow_balance(&chain, token, fuel_address(alice, None)), 1);
    assert!(account_row(&chain, alice).is_none());

    // Storage is charged once, when the transaction is settled: what she
    // cannot pay for is refused there, and nothing of it stays.
    let floor = 1_000_0000u64;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, floor).get()?;
    cannot_be_paid_with(&chain, floor + 1);
    let big = super::helpers::store(&chain, alice, 1, BIG_WRITE);
    assert_eq!(refused_at(&big), at_settlement());
    assert!(
        big.error_text()
            .unwrap()
            .contains("alice has insufficient resource balance"),
        "{:?}",
        big.error_text()
    );
    assert_eq!(
        escrow_balance(&chain, token, fuel_address(alice, None)),
        floor + 1
    );
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// HOW A PAYER LEARNS WHAT A TRANSACTION COST: a UI event to the payer
// alone for every transaction, with the cost and the credit that remains.
// Nothing is kept unless the account asked for it: then a history event
// as well, which it pays for. An account may ask for no event at all.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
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
    // (WHAT ALICE HAS PAID FOR SO FAR: the log entry of each transfer she
    // sent, in bytes and at the curve's price then.)
    let (mut paid_bytes, mut paid_cost) = (0u64, 0i64);
    for (_, told) in &billing_events(&chain).ui {
        if told.account == alice {
            paid_bytes += told.disk_added;
            paid_cost += told.disk_cost;
        }
    }
    assert_eq!(paid_bytes as i64, super::helpers::TRANSFER_LOG);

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
        // A transfer between rows that exist stores ONE THING of the
        // payer's: its entry in the token service's history log (316
        // billed bytes). The transaction's record is the system's
        // (gofractally/psibase#2437).
        let entry = super::helpers::TRANSFER_LOG;
        assert_eq!(
            (
                told.disk_bytes as i64,
                told.disk_added as i64,
                told.disk_removed
            ),
            (entry, entry, 0)
        );
        // What each resource cost, and nothing besides.
        assert!(told.net_cost > 0 && told.cpu_cost > 0 && told.disk_cost > 0);
        paid_bytes += told.disk_added;
        paid_cost += told.disk_cost;
        assert_eq!(
            told.cost,
            (told.net_cost + told.cpu_cost) as i64 + told.disk_cost
        );
        credit = now;
    }
    assert_eq!(
        get_user_resources(&chain, alice, &auth_alice)?.billingEvents,
        0
    );
    assert!(get_billed_history(&chain, alice, &auth_alice).is_empty());

    // A transaction that frees a row is paid no tokens for it: the bytes
    // return to her reserved disk (gofractally/psibase#2445). Its storage
    // is told as what it wrote less what it freed.
    let buffer = crate::tables::tables::BufferConfig {
        threshold_percent: 0,
        capacity: 0,
    };
    Wrapper::push_from(&chain, alice)
        .conf_buffer(Some(buffer))
        .get()?;
    let wrote = billing_events(&chain).ui[0].1;
    // (Her row of settings: a key of 19 bytes and a value of 18, and so
    // 37 + 12 + 5.)
    let settings = super::helpers::table_row_bytes::<_, crate::tables::tables::UserSettingsTable>(
        &chain,
        &crate::tables::tables::UserSettings {
            user: alice,
            auto_fill_threshold_percent: 0,
            buffer_capacity: 0,
        },
    );
    assert_eq!(settings, 54);
    let row = settings as u64;
    assert_eq!(
        (wrote.disk_bytes, wrote.disk_added),
        (settings, row),
        "{wrote:?}"
    );
    assert!(wrote.disk_cost > 0);
    // WHAT IT DID TO HER DISK is in the same record, and her disk after
    // it: the row's bytes from the market, at the curve's price (no surge on a
    // quiet chain), now bytes she has paid for.
    assert_eq!(
        (
            wrote.disk_from_market,
            wrote.disk_from_reserve,
            wrote.disk_freed
        ),
        (row, 0, 0),
        "{wrote:?}"
    );
    assert_eq!(
        (wrote.disk_curve as i64, wrote.disk_surge),
        (wrote.disk_cost, 0)
    );
    assert_eq!(
        (
            wrote.reserved,
            wrote.paid,
            wrote.cost_basis,
            wrote.cost_in_use
        ),
        // (with the log entries of the four transfers she sent before)
        (0, row + paid_bytes, 0, wrote.disk_curve + paid_cost as u64)
    );
    Wrapper::push_from(&chain, alice).conf_buffer(None).get()?;
    let freed = billing_events(&chain).ui[0].1;
    assert_eq!(
        (freed.disk_bytes, freed.disk_removed),
        (-settings, row),
        "{freed:?}"
    );
    assert_eq!(freed.disk_cost, 0);
    assert_eq!(
        (freed.disk_freed, freed.disk_from_market, freed.disk_pooled),
        (row, 0, 0),
        "{freed:?}"
    );
    assert_eq!(
        (
            freed.reserved,
            freed.paid,
            freed.cost_basis,
            freed.cost_in_use
        ),
        // (The freed row's share of what her paid bytes cost goes with
        // it to her reserve; the log entries of her transfers stay paid.)
        {
            let in_use = wrote.disk_curve + paid_cost as u64;
            let basis = in_use * row / (row + paid_bytes);
            (row, paid_bytes, basis, in_use - basis)
        }
    );
    // She stores a large row, and then removes it: the removal costs her
    // its bytes and its time, and her credit falls by that.
    let stored = super::helpers::store(&chain, alice, 1, 4096);
    assert!(stored.error.is_none(), "{:?}", stored.error_text());
    billing_events(&chain);
    let credit = credit_of(&chain, alice, None);
    let removed = super::helpers::unstore(&chain, alice, 1, 1);
    assert!(removed.error.is_none(), "{:?}", removed.error_text());
    let events = billing_events(&chain);
    let told = events
        .ui
        .iter()
        .find(|(readers, _)| readers == &vec![alice])
        .expect("alice's")
        .1;
    assert_eq!(told.disk_bytes, -4096);
    assert!(told.cost > 0 && told.disk_cost == 0, "{told:?}");
    assert_eq!(
        told.cost,
        (told.net_cost + told.cpu_cost) as i64 + told.disk_cost
    );
    assert_eq!(
        credit_of(&chain, alice, None),
        credit - told.cost.unsigned_abs()
    );
    assert_eq!(told.credit, credit_of(&chain, alice, None));

    // ALICE HAS HER BILLING KEPT. From her next transaction on, each has
    // a history event too, with the same figures, read back through the
    // query. Bob's are not kept.
    assert_error(
        Wrapper::push_from(&chain, alice).set_billing_events(3),
        "billing events",
    );
    assert_error(
        Wrapper::push_from(&chain, alice).set_billing_events(BILLING_HISTORY | BILLING_QUIET),
        "billing events",
    );
    Wrapper::push_from(&chain, alice)
        .set_billing_events(BILLING_HISTORY)
        .get()?;
    assert_eq!(
        get_user_resources(&chain, alice, &auth_alice)?.billingEvents,
        BILLING_HISTORY
    );
    // (The transaction that turned it on is the first to be kept.)
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (1, 1));
    let mut told = vec![events.ui[0].1];
    // (What a transfer costs bob, who buys the bytes of its log entry at
    // the market; alice's come out of the disk she has in reserve.)
    let mut bobs = 0u64;
    for _ in 0..2 {
        send(&chain, token, alice, bob, 1).get()?;
        send(&chain, token, bob, alice, 1).get()?;
        let events = billing_events(&chain);
        assert_eq!(events.history, 1, "one for alice's and none for bob's");
        assert_eq!(events.ui.len(), 2);
        assert_eq!(events.ui[0].0, vec![alice]);
        assert_eq!(events.ui[1].0, vec![bob]);
        told.push(events.ui[0].1);
        bobs = events.ui[1].1.cost as u64;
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
        let decimal = |units: i64| {
            format!(
                "{}{}.{:04}",
                if units < 0 { "-" } else { "" },
                units.unsigned_abs() / 10_000,
                units.unsigned_abs() % 10_000
            )
        };
        assert_eq!(record.netCost, decimal(event.net_cost as i64));
        assert_eq!(record.cpuCost, decimal(event.cpu_cost as i64));
        assert_eq!(record.diskCost, decimal(event.disk_cost));
        assert_eq!(record.cost, decimal(event.cost));
        assert_eq!(record.costUnits, event.cost.to_string());
        assert_eq!(record.creditUnits, event.credit.to_string());
        // Her disk after it, as the record kept says it.
        assert_eq!((record.reserved, record.paid), (event.reserved, event.paid));
        assert_eq!(record.costBasisUnits, event.cost_basis.to_string());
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
    set_params(&chain, price, 0);
    billing_events(&chain);
    let owed = fees_owed(&chain, FEES);
    send(&chain, token, alice, bob, 1).get()?;
    let with_record = billing_events(&chain).ui[0].1.cost as u64;
    assert!(
        with_record >= price && with_record < price + 2 * plain,
        "{with_record} for a record of {price}"
    );
    assert!(fees_owed(&chain, FEES) >= owed + price);
    // Bob, whose billing is not kept, pays what he paid.
    send(&chain, token, bob, alice, 1).get()?;
    let without = billing_events(&chain).ui[0].1.cost as u64;
    assert!(
        without < 2 * bobs,
        "{without} where a transfer cost him {bobs}"
    );

    // ALICE ASKS FOR NO EVENT AT ALL: none of either kind. Her credit is
    // charged all the same.
    Wrapper::push_from(&chain, alice)
        .set_billing_events(BILLING_QUIET)
        .get()?;
    billing_events(&chain);
    let credit = credit_of(&chain, alice, None);
    send(&chain, token, alice, bob, 1).get()?;
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (0, 0));
    let quiet_cost = credit - credit_of(&chain, alice, None);
    assert!(quiet_cost > 0 && quiet_cost < 2 * plain);

    // THE DISCOUNT for it is a setting, none unless set. Set to all of
    // the bandwidth and CPU charge: her transaction then costs her what it
    // stores alone, and the fee receiver is owed nothing more for it.
    let owed = fees_owed(&chain, FEES);
    send(&chain, token, alice, bob, 1).get()?;
    assert!(
        fees_owed(&chain, FEES) > owed,
        "with no discount set the fees are owed"
    );
    set_params(&chain, price, 1_000_000);
    let owed = fees_owed(&chain, FEES);
    let credit = credit_of(&chain, alice, None);
    send(&chain, token, alice, bob, 1).get()?;
    assert_eq!(fees_owed(&chain, FEES), owed);
    let discounted = credit - credit_of(&chain, alice, None);
    // (Her transfer stores nothing of hers: the record of the transaction
    // is the system's, gofractally/psibase#2437. It used to be 92 bytes
    // of disk she was charged, which the discount did not cover.)
    assert_eq!(discounted, 0, "against {quiet_cost}");
    // Bob gave nothing up and gets nothing off.
    let owed = fees_owed(&chain, FEES);
    send(&chain, token, bob, alice, 1).get()?;
    assert!(fees_owed(&chain, FEES) > owed);
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .set_billing_params(0u64.into(), 1_000_001),
        "parts per million",
    );
    assert_error(
        Wrapper::push_from(&chain, alice).set_billing_params(0u64.into(), 0),
        "Unauthorized",
    );

    // Back to the default: told again.
    billing_events(&chain);
    Wrapper::push_from(&chain, alice)
        .set_billing_events(0)
        .get()?;
    let events = billing_events(&chain);
    assert_eq!((events.ui.len(), events.history), (1, 0));
    assert!(holds_what_it_owes(&chain, token));
    Ok(())
}

// AN ACCOUNT THAT HAS NEVER BEEN BILLED may choose its events: the choice
// makes its account row, on its own account like any row it writes.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_choice_of_events_is_kept_in_the_account_row(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    // Billing off: nobody is charged, and the choice is still kept.
    Wrapper::push(&chain).init().get()?;
    chain.finish_block();
    Wrapper::push_from(&chain, alice)
        .set_billing_events(BILLING_HISTORY)
        .get()?;
    let row = account_row(&chain, alice).expect("the row");
    assert_eq!((row.fuel, row.events), (0, BILLING_HISTORY));
    // Taking her escrow later keeps it.
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(FEES, token)
        .get()?;
    send(&chain, token, alice, PRODUCER_ACCOUNT, 60_000_0000).get()?;
    buy_fuel(
        &chain,
        token,
        PRODUCER_ACCOUNT,
        PRODUCER_ACCOUNT,
        10_000_0000,
    )
    .get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing()
        .get()?;
    billing_events(&chain);
    let before = records(&chain);
    let sent = send(&chain, token, alice, account!("bob"), 1);
    sent.get()?;
    // (Her row was there: taking her escrow wrote nothing on the system
    // account but the log entry of the transfer that took it.)
    assert_eq!(
        system_writes(&before, &chain, &sent.trace),
        vec![super::helpers::TRANSFER_LOG]
    );
    let row = account_row(&chain, alice).unwrap();
    assert!(row.fuel > 0);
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
        Tokens::push_from(&chain, PRODUCER_ACCOUNT)
            .transfer(
                token,
                Address::own(PRODUCER_ACCOUNT),
                games.clone(),
                amount.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )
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
    let of_main = events
        .ui
        .iter()
        .find(|(_, e)| !e.reserve)
        .expect("the main credit's")
        .1;
    let of_reserve = events
        .ui
        .iter()
        .find(|(_, e)| e.reserve)
        .expect("the reserve's")
        .1;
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
    assert!(reserve_row(&chain, alice, "games").is_none());
    assert_eq!(escrow_balance(&chain, token, games.clone()), 0);
    let main_now = credit_of(&chain, alice, None);
    let moved = reserve + 300_0000;
    assert!(
        main_now > main && main_now < main + moved,
        "{main} then {main_now}, moved {moved}"
    );
    // She is told what closing it cost her; what was moved is not a cost.
    let events = billing_events(&chain);
    assert_eq!(events.ui.len(), 1);
    let told = events.ui[0].1;
    assert_eq!(
        (told.account, told.reserve, told.credit),
        (alice, false, main_now)
    );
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
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_merkle_event_is_not_billed_after_settlement(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    // (Made while nobody is billed: the service that makes an account
    // has no fuel of its own.)
    chain.new_account(account!("dave")).unwrap();
    chain.new_account(account!("erin")).unwrap();
    enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 1_000_0000).get()?;
    send(&chain, token, alice, bob, 1).get()?;
    send(&chain, token, bob, alice, 1).get()?;
    chain.finish_block();
    // What was stored after settlement, net: it waits in `Transact`'s
    // row, and the service is told of it with the next settlement, for
    // the capacity curve; nobody is charged (gofractally/psibase#2437).
    //
    // WHERE IT IS READ. After a transaction with no proven event, as it
    // lies: the start of the next block, which the tester has made by
    // then, stores nothing. After one WITH a proven event, BEFORE that
    // start (`stored_before_the_start`): such a start empties the tree's
    // row and rewrites the merkle service's row of the range, longer or
    // shorter than it was, so the figure read after it is the start's
    // and can be less than nothing (it was -120 here, in case 3, on the
    // first run of this test that read it there: five hashes of the
    // range folded to three).
    let after = |trace: &TransactionTrace| {
        assert_eq!(settlements(trace), 1);
        super::helpers::stored_after(&chain)
    };
    // What one proven event leaves waiting: the tree's row grown by a
    // hash at least, and well inside the budget the system write is
    // given (`Transact`, `merkleTreeBudget`).
    let tree = super::helpers::ONE_HASH..=4096;

    // 1. The sender asks for a proof of its own transfer (flag 1): the
    //    tree's growth is written after settlement, on the system account.
    let (proven, grown) = super::helpers::stored_before_the_start(
        &chain,
        Tokens::pack_from(alice).transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            5.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::PROVE,
            psibase::services::tokens::Terms::NONE,
        ),
    );
    assert!(proven.error.is_none(), "{:?}", proven.error_text());
    assert_eq!(token_calls(&proven), Vec::<String>::new());
    assert_eq!(settlements(&proven), 1);
    assert!(
        tree.contains(&grown),
        "the tree grew by {grown} billed bytes"
    );
    // Without one, nothing is written after settlement at all.
    let plain = send(&chain, token, alice, bob, 1);
    plain.get()?;
    assert_eq!(after(&plain.trace), 0);

    // 2. Bob has a standing order on his fuel escrow: every transfer out of
    //    it is proven. Billing takes it at the END of a transaction, inside
    //    settlement, when the storage charge, which is made there, is more
    //    than his credit: the proof is emitted there.
    let fuel = fuel_address(bob, None);
    Tokens::push_from(&chain, bob)
        .setOrder(token, fuel.clone(), true, None)
        .get()?;
    let credit = credit_of(&chain, bob, None);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 2 * credit).get()?;
    let disk = |bytes: u64| {
        psio::from_pssz::<Quantity>(
            &chain
                .run_action(
                    RunMode::RPC,
                    false,
                    Wrapper::pack_from(bob).get_disk_cost(bytes),
                )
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
    assert!(
        disk(bytes) < 3 * credit - credit / 4,
        "{} for {bytes} bytes, credit {credit}",
        disk(bytes)
    );
    let charged = super::helpers::store(&chain, bob, 1, bytes.max(256));
    assert!(charged.error.is_none(), "{:?}", charged.error_text());
    // Taken inside settlement, in one transfer...
    assert_eq!(token_calls(&charged), vec!["transfer".to_string()]);
    assert_eq!(called_in(&charged, "endTransaction", "transfer"), 1);
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
    let left = credit_of(&chain, bob, None);
    assert!(left < 3 * credit && left > 0);
    // ... which was proven: the tree grew, after settlement, on the
    // system account, and the transaction was settled once. (`store`
    // starts no block after its transaction: this is read before the
    // next start. With the tree's growth, the rows of the transfer
    // settlement made wait too.)
    let grown = after(&charged);
    assert!(
        tree.contains(&grown),
        "the tree grew by {grown} billed bytes"
    );

    // 3. The same before a transaction runs: an account whose fuel
    //    affords less CPU than a block holds is refilled at the start of
    //    its transaction. Erin shows what the first transaction costs;
    //    dave is given that and a little, so that his fuel is under a
    //    block's CPU after it, and more is then paid in.
    let block = block_cpu_cost(&chain);
    let (dave, erin) = (account!("dave"), account!("erin"));
    let order = |who: AccountNumber, bought: u64| {
        buy_fuel(&chain, token, PRODUCER_ACCOUNT, who, bought)
            .get()
            .unwrap();
        Tokens::push_from(&chain, who)
            .setOrder(token, fuel_address(who, None), true, None)
            .get()
            .unwrap();
        credit_of(&chain, who, None)
    };
    let cost = 100_0000 - order(erin, 100_0000);
    let left = order(dave, cost + block / 2);
    assert!(
        left < block,
        "dave has {left} left, a block's CPU costs {block}"
    );
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, dave, 100_0000).get()?;
    // (The proof is emitted at the start, and moves the tree in memory:
    // its row is saved after settlement all the same, so the growth
    // waits here as in the two cases above.)
    let (sent, grown) =
        super::helpers::stored_before_the_start(&chain, Wrapper::pack_from(dave).conf_buffer(None));
    assert!(sent.error.is_none(), "{:?}", sent.error_text());
    assert_eq!(token_calls(&sent), vec!["transfer".to_string()]);
    assert_eq!(called_in(&sent, "startTransaction", "transfer"), 1);
    assert_eq!(settlements(&sent), 1);
    assert!(
        tree.contains(&grown),
        "the tree grew by {grown} billed bytes"
    );
    // And with nothing waiting, nothing moves.
    let sent = Wrapper::push_from(&chain, dave).conf_buffer(None);
    sent.get()?;
    assert_eq!(token_calls(&sent.trace), Vec::<String>::new());
    assert_eq!(after(&sent.trace), 0);
    Ok(())
}
