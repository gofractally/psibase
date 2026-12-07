//! STORAGE IS BILLED ONCE PER TRANSACTION, ON ITS NET (gofractally/psibase#2437).
//!
//! The node counts what every write adds and removes; `Transact` reads the
//! counters before the transaction runs and when its last action has
//! returned, and tells this service the difference in the one settlement
//! call. Here a test service (`t-storage`, the package TestStorage) writes
//! and removes rows of sizes the tests name, in real transactions, and the
//! tests hold what the payer is told, what its credit does, and where the
//! capacity curve stands.
//!
//! A row is billed `128 + max(key + value, 128)` (`ConfigRow::storage_cost`):
//! the stored key of a row of the test service is as long as the test asks
//! (the service's account, the row's number and zeros).

use super::helpers::{
    assert_error, billing_events, buy_fuel, credit_of, enable_billing, initial_setup, send,
};
use super::query::query;
use crate::Wrapper;
use psibase::services::transact;
use psibase::services::virtual_server::{row_cost, Billed};
use psibase::{
    account, tester::PRODUCER_ACCOUNT, AccountNumber, Action, Chain, ConfigRow, DbId, Push,
    ServiceWrapper, StorageSettled, TransactionTrace,
};

type Storage = t_storage::Wrapper;
const ALICE: AccountNumber = account!("alice");

/// One transaction of alice's with these actions of the test service.
fn push(chain: &Chain, actions: Vec<Action>) -> TransactionTrace {
    super::helpers::push_actions(chain, actions)
}

fn put(id: u8, key: u32, value: u32) -> Action {
    Storage::pack_from(ALICE).put(id, key, value)
}
fn remove(id: u8, key: u32) -> Action {
    Storage::pack_from(ALICE).remove(id, key)
}
fn put_wo(id: u8, key: u32, value: u32) -> Action {
    Storage::pack_from(ALICE).put_wo(id, key, value)
}

/// Billing on, alice with fuel, and one transaction of hers behind her (her
/// credit row exists: no escrow is taken in what follows).
fn setup(chain: &Chain) -> psibase::services::token_types::TID {
    let token = initial_setup(chain).unwrap();
    enable_billing(chain, token).unwrap();
    buy_fuel(chain, token, PRODUCER_ACCOUNT, ALICE, 5_000_0000).get().unwrap();
    send(chain, token, ALICE, account!("bob"), 1).get().unwrap();
    billing_events(chain);
    token
}

/// What alice was told of the last transaction, and what was settled.
struct Told {
    billed: Billed,
    settled: StorageSettled,
    /// By how much her credit fell (negative: it rose).
    paid: i64,
}

fn run(chain: &Chain, actions: Vec<Action>) -> Told {
    let before = credit_of(chain, ALICE, None);
    let trace = push(chain, actions);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let settled = trace.storage_settled().expect("the transaction was settled");
    let events = billing_events(chain);
    let billed = events.ui.iter().find(|(readers, _)| readers == &vec![ALICE]).expect("alice is told").1;
    let paid = before as i64 - credit_of(chain, ALICE, None) as i64;
    assert_eq!(billed.cost, paid);
    // The event says what was settled.
    assert_eq!(billed.disk_added, settled.user.objectiveAdded);
    assert_eq!(billed.disk_removed, settled.user.objectiveRemoved);
    assert_eq!(billed.disk_bytes, billed.disk_added as i64 - billed.disk_removed as i64);
    assert_eq!(billed.write_only_bytes, settled.user.writeOnlyAdded);
    assert_eq!(billed.cost, (billed.net_cost + billed.cpu_cost) as i64 + billed.disk_cost);
    Told { billed, settled, paid }
}

fn remaining_capacity(chain: &Chain) -> u64 {
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct Disk {
        remainingCapacity: u64,
    }
    query::<Disk>(chain, Wrapper::SERVICE, "diskPricing", "query { diskPricing { remainingCapacity } }")
        .map(|d| d.remainingCapacity)
        .unwrap()
}

// A ROW OF 4 BYTES COSTS 256, and so does every row up to 128 bytes of key
// and value; above that a row costs 128 more than its key and value.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_row_is_billed_its_overhead_and_at_least_the_minimum(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    // The smallest row the test service writes: a stored key of 9 bytes and
    // no value; and one of 4 bytes of value.
    for (id, key, value, cost) in [(1u8, 9u32, 0u32, 256u64), (2, 9, 4, 256), (3, 28, 100, 256), (4, 29, 100, 257), (5, 9, 5000, 128 + 5009)] {
        assert_eq!(row_cost(key as usize, value as usize), cost);
        let told = run(&chain, vec![put(id, key, value)]);
        assert_eq!((told.billed.disk_added, told.billed.disk_removed), (cost, 0), "row {id}");
        assert!(told.billed.disk_cost > 0);
    }
    // (A row of 4 bytes in all cannot be written by a service: its stored
    // key alone has the service's account. The rule is the node's:)
    assert_eq!(ConfigRow::default().storage_cost(1, 3), 256);
    Ok(())
}

// A TRANSACTION THAT REMOVES A ROW AND ADDS ONE OF EQUAL COST UNDER ANOTHER
// KEY IS CHARGED NOTHING for storage: what it pays is its bytes and its time.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn replacing_a_row_by_one_of_equal_cost_under_another_key_costs_nothing(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let first = run(&chain, vec![put(1, 20, 5000)]);
    assert!(first.billed.disk_cost > 0);
    let capacity = remaining_capacity(&chain);

    let swapped = run(&chain, vec![remove(1, 20), put(2, 20, 5000)]);
    assert_eq!((swapped.billed.disk_added, swapped.billed.disk_removed), (5148, 5148));
    assert_eq!(swapped.billed.disk_bytes, 0);
    assert_eq!(swapped.billed.disk_cost, 0, "no charge, and no refund fee");
    assert_eq!(swapped.paid, (swapped.billed.net_cost + swapped.billed.cpu_cost) as i64);
    // The curve moved by what the system stored (the record of the
    // transaction, the start of a block) and by nothing of the user's:
    // a few hundred bytes, where the rows are five thousand.
    let moved = capacity as i64 - remaining_capacity(&chain) as i64;
    assert!(moved.abs() < 2000, "the curve moved by {moved}");
    chain.finish_block();
    assert!(super::chain::check_disk_invariant("a row replaced under another key", &chain));

    // The other order of the same writes: the same.
    let again = run(&chain, vec![put(3, 20, 5000), remove(2, 20)]);
    assert_eq!((again.billed.disk_bytes, again.billed.disk_cost), (0, 0));
    Ok(())
}

// THE ORDER OF THE WRITES DOES NOT MATTER: adding a big row and deleting a
// bigger one costs what deleting the bigger and adding the big one costs.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_order_of_writes_does_not_change_the_charge(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    // Two bigger rows to delete, one in each transaction.
    run(&chain, vec![put(1, 20, 9000), put(2, 20, 9000)]);

    let add_then_delete = run(&chain, vec![put(3, 20, 4000), remove(1, 20)]);
    let delete_then_add = run(&chain, vec![remove(2, 20), put(4, 20, 4000)]);
    for told in [&add_then_delete, &delete_then_add] {
        assert_eq!((told.billed.disk_added, told.billed.disk_removed), (4148, 9148));
        assert_eq!(told.billed.disk_bytes, -5000);
        assert!(told.billed.disk_cost < 0, "a net decrease is refunded");
    }
    // The same refund but for where the curve stood (the first moved it
    // by 5000 bytes of very many): within a unit in a thousand.
    let (a, b) = (add_then_delete.billed.disk_cost, delete_then_add.billed.disk_cost);
    assert!((a - b).abs() * 1000 <= a.abs(), "{a} and {b}");

    // And a net increase, in both orders.
    run(&chain, vec![put(5, 20, 1000), put(6, 20, 1000)]);
    let add_first = run(&chain, vec![put(7, 20, 7000), remove(5, 20)]);
    let delete_first = run(&chain, vec![remove(6, 20), put(8, 20, 7000)]);
    for told in [&add_first, &delete_first] {
        assert_eq!(told.billed.disk_bytes, 6000);
        assert!(told.billed.disk_cost > 0);
    }
    let (a, b) = (add_first.billed.disk_cost, delete_first.billed.disk_cost);
    assert!((a - b).abs() * 1000 <= a.abs(), "{a} and {b}");
    Ok(())
}

// A NET DECREASE IS REFUNDED, LESS THE FEE: once, for the net of the
// transaction. The fee is the capacity curve's (half of the gross refund).
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_net_decrease_is_refunded_less_the_fee(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let wrote = run(&chain, vec![put(1, 20, 50_000), put(2, 20, 1000)]);
    assert_eq!(wrote.billed.disk_bytes, 50_148 + 1148);

    // What the service quotes for the net decrease, asked before.
    let quote = |bytes: u64| -> u64 {
        psio::from_pssz::<psibase::services::token_types::Quantity>(
            &chain
                .run_action(psibase::RunMode::RPC, false, Wrapper::pack_from(ALICE).disk_ref_quote(bytes))
                .action_traces[0]
                .raw_retval,
        )
        .unwrap()
        .value
    };
    let cost_quote = |bytes: u64| -> u64 {
        psio::from_pssz::<psibase::services::token_types::Quantity>(
            &chain
                .run_action(psibase::RunMode::RPC, false, Wrapper::pack_from(ALICE).get_disk_cost(bytes))
                .action_traces[0]
                .raw_retval,
        )
        .unwrap()
        .value
    };
    let quoted = quote(50_148 - 2148);
    // Removes the big row, writes one of 2000: a net decrease of 48000.
    let freed = run(&chain, vec![remove(1, 20), put(3, 20, 2000)]);
    assert_eq!(freed.billed.disk_bytes, -48_000);
    // The refund is what was quoted for the net. (To a unit or two: the
    // start of the block the transaction is in moves the curve by a few
    // hundred bytes of the system's between the quote and the settlement.)
    let refund = -freed.billed.disk_cost;
    assert!((refund - quoted as i64).abs() <= 2, "refunded {refund}, quoted {quoted}");
    // Half of the gross refund was kept: what the same bytes cost to store
    // again is twice the refund (within a part in a hundred: the curve).
    let again = cost_quote(48_000) as i64;
    assert!((again - 2 * refund).abs() * 100 <= again, "{again} to store, {refund} refunded");
    // Her credit rose by the refund less what the transaction's bytes and
    // time cost.
    assert_eq!(freed.paid, (freed.billed.net_cost + freed.billed.cpu_cost) as i64 - refund);
    assert!(super::credit::holds_what_it_owes(&chain, token));
    Ok(())
}

// A REPLACED ROW CROSSING THE 128-BYTE MINIMUM, in each direction: below
// it a row's size does not matter; above it every byte does.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_replaced_row_crossing_the_minimum(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    // 20 + 30 = 50 bytes: 256.
    let small = run(&chain, vec![put(1, 20, 30)]);
    assert_eq!(small.billed.disk_added, 256);
    // Replaced by 20 + 100 = 120, still under the minimum: nothing.
    let grown_below = run(&chain, vec![put(1, 20, 100)]);
    assert_eq!((grown_below.billed.disk_added, grown_below.billed.disk_removed, grown_below.billed.disk_cost), (0, 0, 0));
    // Up across it, to 20 + 300 = 320: 448 - 256 = 192 more.
    let up = run(&chain, vec![put(1, 20, 300)]);
    assert_eq!((up.billed.disk_added, up.billed.disk_removed), (192, 0));
    assert!(up.billed.disk_cost > 0);
    // Down across it, to 20 + 10: 192 less.
    let down = run(&chain, vec![put(1, 20, 10)]);
    assert_eq!((down.billed.disk_added, down.billed.disk_removed), (0, 192));
    assert!(down.billed.disk_cost < 0);
    // Up and down in one transaction: no net, no charge.
    let both = run(&chain, vec![put(1, 20, 300), put(1, 20, 10)]);
    assert_eq!((both.billed.disk_added, both.billed.disk_removed, both.billed.disk_cost), (192, 192, 0));
    Ok(())
}

// THE SYSTEM'S OWN WRITES ARE NOT THE USER'S: the record of the
// transaction, the payer's credit row made when its escrow is first taken,
// and what settlement writes. A transaction that writes nothing of its own
// is told no storage and charged none.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_systems_own_writes_are_not_the_users(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, ALICE, 5_000_0000).get()?;
    billing_events(&chain);

    // Her first transaction: her escrow is taken and her credit row made,
    // before her action runs. It removes nothing and writes one row of
    // her own.
    assert!(super::helpers::credit_row(&chain, ALICE, None).is_none());
    let first = run(&chain, vec![put(1, 20, 1000)]);
    assert!(super::helpers::credit_row(&chain, ALICE, None).is_some());
    assert_eq!((first.billed.disk_added, first.billed.disk_removed), (1148, 0), "her row and nothing else");
    // The system's: the credit row and the record of the transaction, a
    // row each of the least cost.
    println!("SYSTEM first transaction: {:?}", first.settled.system);
    assert!(first.settled.system.objectiveAdded >= 2 * 256, "{:?}", first.settled.system);

    // A transaction that stores nothing of its own.
    let nothing = run(&chain, vec![remove(9, 20)]);
    assert_eq!((nothing.billed.disk_added, nothing.billed.disk_removed, nothing.billed.disk_cost), (0, 0, 0));
    // The record of the transaction (Transact's bookkeeping) is the
    // system's: one row of the least cost.
    println!("SYSTEM a transaction that writes nothing: {:?}", nothing.settled.system);
    assert_eq!(nothing.settled.system.objectiveAdded - nothing.settled.system.objectiveRemoved, 256);

    // Every byte there is is on the capacity curve, the system's included.
    chain.finish_block();
    assert!(super::chain::check_disk_invariant("the system's own writes", &chain));
    Ok(())
}

// WRITE-ONLY PUTS ARE RECORDED AND NOT CHARGED.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn write_only_puts_are_recorded_and_not_charged(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let plain = run(&chain, vec![remove(9, 20)]);
    let written = run(&chain, vec![put_wo(1, 20, 3000), put_wo(1, 20, 3000)]);
    // Bytes written, not a net: the second put of the same row counts
    // whole. (The events of the transaction itself are written there too.)
    assert!(written.billed.write_only_bytes >= plain.billed.write_only_bytes + 2 * 3148, "{:?}", written.billed);
    assert_eq!((written.billed.disk_added, written.billed.disk_removed, written.billed.disk_cost), (0, 0, 0));
    assert_eq!(written.paid, (written.billed.net_cost + written.billed.cpu_cost) as i64);
    Ok(())
}

// A FAILED TRANSACTION CHARGES NOTHING and leaves nothing: no row, no
// charge, the curve where it was.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_failed_transaction_charges_nothing(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    chain.finish_block();
    let (credit, capacity) = (credit_of(&chain, ALICE, None), remaining_capacity(&chain));
    let failed = push(&chain, vec![put(1, 20, 50_000), Storage::pack_from(ALICE).fail()]);
    assert!(failed.error_text().unwrap().contains("as asked"));
    assert!(failed.storage_settled().is_none());
    assert_eq!(credit_of(&chain, ALICE, None), credit);
    assert_eq!(remaining_capacity(&chain), capacity);
    assert!(billing_events(&chain).ui.is_empty());
    // The row is not there: writing it now is a new row.
    let told = run(&chain, vec![put(1, 20, 50_000)]);
    assert_eq!(told.billed.disk_added, 50_148);

    // One she cannot pay for is refused at settlement, whole.
    let credit = credit_of(&chain, ALICE, None);
    let big: Vec<Action> = (10u8..40).map(|id| put(id, 20, 8_000_000)).collect();
    let refused = push(&chain, big);
    assert!(refused.error_text().unwrap().contains("insufficient"), "{:?}", refused.error_text());
    assert_eq!(credit_of(&chain, ALICE, None), credit);
    Ok(())
}

// THE TWO NUMBERS ARE THE PRODUCERS' TO SET, within the node's range, and a
// change applies from the next transaction.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_producers_set_the_two_cost_numbers(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let set_overhead = |bytes: u32| chain.propose::<transact::Wrapper>(PRODUCER_ACCOUNT, transact::SERVICE).setStorageRowOverhead(bytes);
    let set_min = |bytes: u32| chain.propose::<transact::Wrapper>(PRODUCER_ACCOUNT, transact::SERVICE).setStorageMinObject(bytes);

    // Nobody but the service itself (the producers' staged transaction).
    assert_error(transact::Wrapper::push_from(&chain, ALICE).setStorageRowOverhead(1), "Wrong sender");
    assert_error(transact::Wrapper::push_from(&chain, ALICE).setStorageMinObject(1), "Wrong sender");
    // The range.
    assert_error(set_overhead(ConfigRow::STORAGE_COST_CEILING + 1), "storageRowOverhead must be at most 65536");
    assert_error(set_min(ConfigRow::STORAGE_COST_CEILING + 1), "storageMinObject must be at most 65536");

    // The transaction that sets a number is itself counted with the old
    // one; the next with the new.
    let before = run(&chain, vec![put(1, 20, 30)]);
    assert_eq!(before.billed.disk_added, 256);
    set_overhead(1000).get()?;
    set_min(500).get()?;
    let config = chain.kv_get::<ConfigRow, _>(DbId::Native, &ConfigRow::default().key()).unwrap().unwrap();
    assert_eq!((config.storageRowOverhead, config.storageMinObject), (Some(1000), Some(500)));
    billing_events(&chain);
    let after = run(&chain, vec![put(2, 20, 30)]);
    assert_eq!(after.billed.disk_added, 1500);
    let big = run(&chain, vec![put(3, 20, 700)]);
    assert_eq!(big.billed.disk_added, 1720);
    // Removed at the values in force when it is removed.
    let removed = run(&chain, vec![remove(1, 20)]);
    assert_eq!(removed.billed.disk_removed, 1500);

    // The ends of the range are accepted: 0 bills a row its key and value.
    set_overhead(0).get()?;
    set_min(0).get()?;
    billing_events(&chain);
    let bare = run(&chain, vec![put(4, 20, 30)]);
    assert_eq!(bare.billed.disk_added, 50);
    set_overhead(ConfigRow::STORAGE_COST_CEILING).get()?;
    set_min(ConfigRow::STORAGE_COST_CEILING).get()?;
    // And can be set back from there.
    set_overhead(128).get()?;
    set_min(128).get()?;
    Ok(())
}

// THE ESTIMATE QUERIES: the two numbers, a row's cost, and that the charge
// for a net increase is what `diskCost` quoted for it.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn the_estimate_is_the_charge(chain: Chain) -> Result<(), psibase::Error> {
    setup(&chain);
    let reply: serde_json::Value = chain.graphql(
        Wrapper::SERVICE,
        "query { storageCost { rowOverhead minObject } rowCost(keyLen: 20, valueLen: 5000) billingToken { id precision symbol } diskCost(bytes: 5148) }",
    )?;
    let data = &reply["data"];
    assert_eq!(data["storageCost"]["rowOverhead"], 128, "{reply}");
    assert_eq!(data["storageCost"]["minObject"], 128);
    assert_eq!(data["rowCost"], 5148);
    assert_eq!(data["billingToken"]["precision"], 4);
    let quoted: u64 = data["diskCost"].as_str().unwrap().replace('.', "").parse().unwrap();
    assert!(quoted > 0);
    // What the system stores for the transaction moves the curve after
    // the payer's charge is taken.
    let told = run(&chain, vec![put(1, 20, 5000)]);
    assert_eq!(told.billed.disk_bytes, 5148);
    // (To a unit or two: the start of the block moves the curve by a
    // few hundred bytes of the system's after the quote.)
    assert!((told.billed.disk_cost - quoted as i64).abs() <= 2, "charged {}, quoted {quoted}", told.billed.disk_cost);
    Ok(())
}

// A BOOT, AND A CHAIN THAT DOES NOT BILL: no payer, nobody charged; what is
// stored is on the capacity curve all the same.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn without_a_payer_storage_is_on_the_curve_alone(chain: Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    // The service is initialized (the curve counts), billing is not on.
    Wrapper::push(&chain).init().get()?;
    chain.finish_block();
    assert!(super::chain::check_disk_invariant("after init", &chain));
    let capacity = remaining_capacity(&chain);
    let trace = push(&chain, vec![put(1, 20, 5000)]);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let settled = trace.storage_settled().expect("settled");
    assert_eq!(settled.user.objectiveAdded, 5148);
    assert!(billing_events(&chain).ui.is_empty(), "nobody is billed");
    assert!(capacity - remaining_capacity(&chain) >= 5148);
    assert!(super::chain::check_disk_invariant("no payer", &chain));
    let _ = token;
    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn zz_diag(chain: Chain) -> Result<(), psibase::Error> {
    use super::chain::check_disk_invariant as inv;
    let rows = |chain: &Chain| {
        let mut all = std::collections::BTreeMap::new();
        for db in [DbId::Native, DbId::Service] {
            for (key, value) in chain.database_rows(db) {
                all.insert((db as u32, key), value);
            }
        }
        all
    };
    let diff = |what: &str, a: &std::collections::BTreeMap<(u32, Vec<u8>), usize>, b: &std::collections::BTreeMap<(u32, Vec<u8>), usize>| {
        for (k, v) in a {
            match b.get(k) {
                None => println!("{what} GONE db{} key {:02x?} ({}) value {v}", k.0, &k.1[..k.1.len().min(24)], k.1.len()),
                Some(w) if w != v => println!("{what} RESIZED db{} key {:02x?} ({}) value {v} -> {w}", k.0, &k.1[..k.1.len().min(24)], k.1.len()),
                _ => {}
            }
        }
        for (k, v) in b {
            if !a.contains_key(k) {
                println!("{what} NEW db{} key {:02x?} ({}) value {v}", k.0, &k.1[..k.1.len().min(24)], k.1.len());
            }
        }
    };
    let step = |what: &str, before: &std::collections::BTreeMap<(u32, Vec<u8>), usize>| {
        inv(what, &chain);
        println!("{what} remaining {}", remaining_capacity(&chain));
        let now = rows(&chain);
        diff(what, before, &now);
        now
    };
    let r = rows(&chain);
    chain.start_block();
    let r = step("E1 start_block", &r);
    chain.finish_block();
    let r = step("E2 finish_block", &r);
    chain.start_block();
    let r = step("E3 start_block", &r);
    chain.finish_block();
    let r = step("E4 finish_block", &r);
    chain.start_block();
    let r = step("E5 start_block", &r);
    let t = super::helpers::push_actions(&chain, vec![Storage::pack_from(PRODUCER_ACCOUNT).put(1, 20, 5000)]);
    println!("E6 error {:?} settled {:?} tail {}", t.error_text(), t.storage_settled(), super::helpers::stored_after(&t));
    let r = step("E6 put", &r);
    chain.finish_block();
    let r = step("E7 finish_block", &r);
    chain.start_block();
    let r = step("E8 start_block", &r);
    chain.finish_block();
    let r = step("E9 finish_block", &r);
    chain.start_block();
    let _ = step("E10 start_block", &r);
    Ok(())
}
