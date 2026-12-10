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
    // (The producer's proposals store rows and remove them in a later
    // root action: paid for, and returned to its reserved disk, not to
    // its fuel.)
    buy_fuel(chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, 20_000_0000).get().unwrap();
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
    // (Her first transaction takes her escrow into her credit: then the
    // credit does not fall by what the transaction cost.)
    let had_row = super::helpers::account_row(chain, ALICE).is_some();
    let before = credit_of(chain, ALICE, None);
    let trace = push(chain, actions);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    let settled = trace.storage_settled().expect("the transaction was settled");
    let events = billing_events(chain);
    let billed = events.ui.iter().find(|(readers, _)| readers == &vec![ALICE]).expect("alice is told").1;
    let paid = before as i64 - credit_of(chain, ALICE, None) as i64;
    if had_row {
        assert_eq!(billed.cost, paid);
    }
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

    // The other order of the same writes, as two root actions: a use
    // followed by a free. The use is paid for, and the freed bytes are
    // hers, reserved (gofractally/psibase#2445; VS-O23, open).
    let again = run(&chain, vec![put(3, 20, 5000), remove(2, 20)]);
    assert_eq!(again.billed.disk_bytes, 0);
    assert!(again.billed.disk_cost > 0);
    assert_eq!(super::disk::disk_of(&chain, ALICE).reserved, 5148);
    Ok(())
}

// EACH ROOT ACTION IS SETTLED FOR ITS OWN NET, IN ORDER
// (gofractally/psibase#2445; the disk tests in `disk.rs` hold the
// arithmetic). Removing a bigger row and then adding a big one uses what
// the removal credited: no tokens. Adding first is paid for, and the
// removal then returns to her reserved disk.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn each_root_action_is_settled_in_order(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    // Two bigger rows to delete, one in each transaction.
    run(&chain, vec![put(1, 20, 9000), put(2, 20, 9000)]);

    let add_then_delete = run(&chain, vec![put(3, 20, 4000), remove(1, 20)]);
    let delete_then_add = run(&chain, vec![remove(2, 20), put(4, 20, 4000)]);
    for told in [&add_then_delete, &delete_then_add] {
        assert_eq!((told.billed.disk_added, told.billed.disk_removed), (4148, 9148));
        assert_eq!(told.billed.disk_bytes, -5000);
    }
    assert!(add_then_delete.billed.disk_cost > 0, "a use followed by a free: the use is paid for");
    assert_eq!(delete_then_add.billed.disk_cost, 0, "a free followed by a use: no tokens");
    // No tokens are ever paid for freed storage: it is hers, reserved.
    let held = super::disk::disk_of(&chain, ALICE);
    assert_eq!(held.reserved, 9148 + 5000);
    assert_eq!(held.paid, 2 * 4148);

    // And a net increase, in both orders: both draw on the reservation.
    let add_first = run(&chain, vec![put(7, 20, 7000), remove(3, 20)]);
    let delete_first = run(&chain, vec![remove(4, 20), put(8, 20, 7000)]);
    for told in [&add_first, &delete_first] {
        assert_eq!(told.billed.disk_bytes, 3000);
        assert_eq!(told.billed.disk_cost, 0, "covered by her reserved disk");
    }
    assert_eq!(super::disk::disk_of(&chain, ALICE).reserved, 9148 + 5000 - 2 * 3000);
    assert!(super::credit::holds_what_it_owes(&chain, token));
    Ok(())
}

// A NET DECREASE RETURNS TO THE PAYER'S RESERVED DISK. NO TOKENS ARE PAID
// FOR IT (VS-R25): her credit falls by her transaction's bytes and time.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_net_decrease_returns_to_the_reservation(chain: Chain) -> Result<(), psibase::Error> {
    let token = setup(&chain);
    let wrote = run(&chain, vec![put(1, 20, 50_000), put(2, 20, 1000)]);
    assert_eq!(wrote.billed.disk_bytes, 50_148 + 1148);

    // Removes the big row, writes one of 2000: a net decrease of 48000.
    let freed = run(&chain, vec![remove(1, 20), put(3, 20, 2000)]);
    assert_eq!(freed.billed.disk_bytes, -48_000);
    assert_eq!(freed.billed.disk_cost, 0, "no refund of tokens");
    assert_eq!(freed.paid, (freed.billed.net_cost + freed.billed.cpu_cost) as i64);
    let held = super::disk::disk_of(&chain, ALICE);
    assert_eq!((held.reserved, held.paid), (48_000, 1148 + 2148));
    // What giving the 48000 bytes back would pay: nine tenths of what
    // they cost her, whatever the price is now.
    let give_back = super::disk::quote_give_back(&chain, ALICE, 48_000);
    let basis = held.cost_basis;
    println!("48000 bytes freed: her basis for them {basis}; giving them back pays {give_back}; all her rows cost her {}", wrote.billed.disk_cost);
    assert_eq!(give_back, basis - basis.div_ceil(10));
    assert!(basis < wrote.billed.disk_cost as u64);
    // Storing 48000 again costs her nothing: it is her reserved disk.
    let stored = run(&chain, vec![put(4, 20, 48_000 - 148)]);
    assert_eq!((stored.billed.disk_bytes, stored.billed.disk_cost), (48_000, 0));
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
    assert_eq!(down.billed.disk_cost, 0, "freed into her reserved disk");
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
    assert!(super::helpers::account_row(&chain, ALICE).is_none());
    let first = run(&chain, vec![put(1, 20, 1000)]);
    assert!(super::helpers::account_row(&chain, ALICE).is_some());
    assert_eq!((first.billed.disk_added, first.billed.disk_removed), (1148, 0), "her row and nothing else");
    // The system's: the credit row, a row of the least cost, and the
    // record of the transaction: an entry in the row of the second it
    // expires in, which is a row of the least cost if this transaction
    // opened it and nothing more if it joined one
    // (gofractally/psibase#2475).
    println!("SYSTEM first transaction: {:?}", first.settled.system);
    assert!(first.settled.system.objectiveAdded >= 256, "{:?}", first.settled.system);

    // A transaction that stores nothing of its own.
    let nothing = run(&chain, vec![remove(9, 20)]);
    assert_eq!((nothing.billed.disk_added, nothing.billed.disk_removed, nothing.billed.disk_cost), (0, 0, 0));
    // The record of the transaction (Transact's bookkeeping) is the
    // system's: a row of the least cost where it opened its second's row,
    // nothing where it joined one.
    println!("SYSTEM a transaction that writes nothing: {:?}", nothing.settled.system);
    let system = nothing.settled.system.objectiveAdded - nothing.settled.system.objectiveRemoved;
    assert!(system == 256 || system == 0, "{:?}", nothing.settled.system);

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
    let token = setup(&chain);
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

    // (At the ceiling every row a proposal stores is 131072 billed bytes:
    // paid for, and returned to the producer's reserved disk. Fuel for it.)
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, super::helpers::ISSUER, 100_0000).get()?;
    buy_fuel(&chain, token, super::helpers::ISSUER, PRODUCER_ACCOUNT, 100_000_000_0000).get()?;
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
    // few hundred bytes of the system's after the quote. Asked in the
    // transaction's own block it is the same to the unit: `disk.rs`.)
    assert!((told.billed.disk_cost - quoted as i64).abs() <= 2, "charged {}, quoted {quoted}", told.billed.disk_cost);
    // The two numbers, as the action says them.
    let cost = psio::from_pssz::<psibase::services::virtual_server::StorageCost>(
        &chain
            .run_action(psibase::RunMode::RPC, false, Wrapper::pack_from(ALICE).get_storage_cost())
            .action_traces[0]
            .raw_retval,
    )
    .unwrap();
    assert_eq!((cost.row_overhead, cost.min_object), (128, 128));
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
