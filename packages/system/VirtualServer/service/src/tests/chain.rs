use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use psibase::{
    account,
    services::{
        auth_sig::SubjectPublicKeyInfo,
        credentials,
        invite::{self, InvPayload},
        token_types::{Decimal, Quantity},
        tokens::Address,
        virtual_server::{fees_address, fuel_address},
    },
    *,
};
use rand::Rng;
use std::str::FromStr;

use crate::tables::capacity_limit_pricing::Curve;
use crate::Wrapper;

use super::utils::{fmt_mb, fmt_num, fmt_sys};

use super::helpers::{
    account_row, assert_error, buy_fuel, check_balance, credit_of,
    enable_billing as setup_enable_billing, escrow_balance, fees_held, initial_setup, own_balance,
    reserve_row, send, system_writes, Tokens, FEES,
};
use super::query::{
    get_billing_config, get_disk_state, get_invite_cost, get_network_vars, get_server_specs,
    get_user_resources, DiskPricingState,
};

fn consumption_details(
    label: &str,
    chain: &psibase::Chain,
    _account: AccountNumber,
    _auth_token: &str,
) -> DiskPricingState {
    // (Billing is off in the tests that print this, and nothing is kept
    // per account while it is: what was consumed is the curve's figure.)
    let disk = get_disk_state(chain);
    let consumed = disk.max_capacity - disk.remaining_capacity;
    println!("--- {} ---", label);
    println!("  consumed:      {} bytes", fmt_num(consumed as u64));
    println!("  remaining_cap: {} MB", fmt_mb(disk.remaining_capacity));
    println!("  unpaid:        {} bytes", fmt_num(disk.unpaid));
    println!(
        "  collateral:    {}",
        fmt_sys(disk.collateral.quantity.value)
    );
    println!(
        "  spot per MB:   {}",
        fmt_sys(disk.spot_price.quantity.value)
    );
    disk
}

// shortfall tracking after consumption, capacity increases, and supply reductions
/// An account's fuel, asked as that account (the action tells nobody
/// else), as a read with no transaction, so that asking costs it nothing.
pub(super) fn fuel_of(chain: &psibase::Chain, account: AccountNumber) -> Quantity {
    let has = psio::from_pssz::<psibase::services::virtual_server::Fuel>(
        &chain
            .run_action(
                RunMode::RPC,
                false,
                Wrapper::pack_from(account).get_resources(account),
            )
            .action_traces[0]
            .raw_retval,
    )
    .unwrap();
    // (Its fuel and what waits in its escrow: two figures.)
    Quantity::new(has.fuel + has.escrow)
}

// THE CURVE HOLDS NOTHING IT WAS NOT PAID (VS-R29). With billing off every
// byte is one nobody paid for: it takes capacity and raises the price, and
// the collateral stays at nothing. More capacity and a lower budget lower
// the price; neither changes what is held.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn unpaid_bytes_capacity_and_budget_move_the_price_not_the_collateral(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    chain.finish_block();

    let token_prod = chain.login(PRODUCER_ACCOUNT, Wrapper::SERVICE)?;

    let initial = get_disk_state(&chain);
    assert_eq!(
        initial.collateral.quantity.value, 0,
        "nobody has paid for a byte"
    );
    assert!(
        initial.unpaid > 0,
        "what the first block stored is counted, unpaid"
    );
    assert_eq!(
        initial.unpaid,
        initial.max_capacity - initial.remaining_capacity
    );

    // Increase server storage to accommodate increased obj allocation
    let mut specs = get_server_specs(&chain);
    specs.storage_bytes *= 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_specs(specs)
        .get()?;
    chain.finish_block();
    let stored = consumption_details("After a transaction", &chain, PRODUCER_ACCOUNT, &token_prod);
    // The transaction stored rows (billing is off: nobody paid): less is
    // left, the same nothing is held, the price is higher.
    assert!(stored.remaining_capacity < initial.remaining_capacity);
    assert_eq!(
        stored.unpaid,
        stored.max_capacity - stored.remaining_capacity
    );
    assert_eq!(stored.collateral.quantity.value, 0);
    assert!(stored.spot_price.quantity.value > initial.spot_price.quantity.value);
    // The price is the curve's through the point it is at: (x + x0) / (y + y0).
    let curve = Curve::new(
        0,
        stored.remaining_capacity,
        stored.max_reserve.quantity.value,
        stored.max_capacity,
        stored.curve_d,
    );
    assert_eq!(stored.spot_price.quantity.value, curve.spot_price());

    // Increase obj storage allocation
    let mut vars = get_network_vars(&chain);
    vars.obj_storage_bytes *= 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_network_variables(vars)
        .get()?;

    let after_alloc = consumption_details(
        "After allocating more obj storage",
        &chain,
        PRODUCER_ACCOUNT,
        &token_prod,
    );
    assert!(after_alloc.max_capacity > stored.max_capacity);
    assert!(
        after_alloc.spot_price.quantity.value < stored.spot_price.quantity.value,
        "the price falls when capacity is added"
    );
    assert_eq!(after_alloc.collateral.quantity.value, 0);

    // Reduce the budget: the price falls further
    let decrease = initial.max_reserve.quantity.value / 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .reduce_disk_budget(Quantity::from(decrease))
        .get()?;

    let after_supply_decrease = consumption_details(
        "After reducing the budget",
        &chain,
        PRODUCER_ACCOUNT,
        &token_prod,
    );
    assert!(
        after_supply_decrease.spot_price.quantity.value < after_alloc.spot_price.quantity.value,
        "the price falls when the budget is lowered"
    );
    assert_eq!(after_supply_decrease.collateral.quantity.value, 0);

    chain.finish_block();
    assert!(
        check_disk_invariant("end of unpaid_bytes_capacity_and_budget", &chain),
        "disk accounting invariant violated"
    );

    Ok(())
}

// Increasing/decreasing server storage, and checking allocation/deallocation semantics
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn server_storage(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.finish_block();

    let alloc_before = get_network_vars(&chain).obj_storage_bytes;

    let mut specs = get_server_specs(&chain);
    specs.storage_bytes *= 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_specs(specs.clone())
        .get()?;

    let alloc_after = get_network_vars(&chain).obj_storage_bytes;
    // Increasing server storage should not automatically increase allocated obj storage bytes
    assert_eq!(
        alloc_before, alloc_after,
        "Allocated bytes grew unexpectedly"
    );

    // Should be able to drop server storage since nothing extra was allocated
    specs.storage_bytes /= 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_specs(specs.clone())
        .get()?;

    // Grow it again, allocate some, and then reducing should fail
    specs.storage_bytes *= 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_specs(specs.clone())
        .get()?;
    let mut vars = get_network_vars(&chain);
    vars.obj_storage_bytes *= 3;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_network_variables(vars.clone())
        .get()?;
    specs.storage_bytes /= 2;
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .set_specs(specs.clone()),
        "Storage space cannot be decreased below what has already been allocated to the network",
    );

    // Can't allocate above what is available according to the server specs
    vars.obj_storage_bytes *= 2;
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .set_network_variables(vars),
        "Total storage allocation must not exceed available server storage",
    );

    chain.finish_block();
    assert!(
        check_disk_invariant("end of server_storage", &chain),
        "disk accounting invariant violated"
    );

    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn metering(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");

    let token = initial_setup(&chain)?;

    let auth_prod = chain.login(PRODUCER_ACCOUNT, Wrapper::SERVICE)?;
    let auth_alice = chain.login(alice, Wrapper::SERVICE)?;

    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(FEES, token)
        .get()?;

    let config = get_billing_config(&chain)?;
    assert!(config.feeReceiver == FEES.to_string());
    assert_eq!(
        Wrapper::push(&chain).get_billing_token().get()?,
        Some(token)
    );

    let min_resource_buffer = get_user_resources(&chain, PRODUCER_ACCOUNT, &auth_prod)?
        .bufferCapacity
        .quantity
        .value;

    check_balance(&chain, token, PRODUCER_ACCOUNT, 0);
    send(&chain, token, alice, PRODUCER_ACCOUNT, min_resource_buffer).get()?;

    // Filling the resource buffer is a transfer into one's fuel: the resource
    // service is not called. What is bought waits in the escrow, and is part
    // of what the account has.
    buy_fuel(
        &chain,
        token,
        PRODUCER_ACCOUNT,
        PRODUCER_ACCOUNT,
        min_resource_buffer / 2,
    )
    .get()?;
    assert_eq!(
        get_user_resources(&chain, PRODUCER_ACCOUNT, &auth_prod)?
            .balance
            .quantity
            .value,
        min_resource_buffer / 2
    );
    let rest = min_resource_buffer - min_resource_buffer / 2;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, rest).get()?;
    assert_eq!(
        get_user_resources(&chain, PRODUCER_ACCOUNT, &auth_prod)?
            .balance
            .quantity
            .value,
        min_resource_buffer
    );

    // Fuel cannot be taken back out by its owner, nor by whoever paid it in.
    assert_error(
        super::helpers::moved(Tokens::push_from(&chain, PRODUCER_ACCOUNT).transfer(
            token,
            fuel_address(PRODUCER_ACCOUNT, None),
            Address::own(PRODUCER_ACCOUNT),
            1u64.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )),
        "",
    );

    // Send some more tokens to the producer account
    send(&chain, token, alice, PRODUCER_ACCOUNT, 50_000_0000).get()?;

    // Verify enable billing
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing()
        .get()?;

    // Verify alice out of resources
    // This shows that alice cannot even buy herself resources
    assert_error(
        buy_fuel(&chain, token, alice, alice, 10_0000),
        "alice has insufficient resource balance",
    );

    // Producer can buy her some
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, min_resource_buffer).get()?;
    assert_eq!(
        get_user_resources(&chain, alice, &auth_alice)?
            .balance
            .quantity
            .value,
        min_resource_buffer
    );

    // Now alice can transact
    let result = send(&chain, token, alice, bob, 23_0000);
    println!("{}", chain.trace_disk_usage(&result.trace));
    result.get()?;

    chain.finish_block();

    let balance = get_user_resources(&chain, alice, &auth_alice)?
        .balance
        .quantity
        .value;
    assert!(balance < min_resource_buffer.into());

    println!("alice resource balance: {}", fmt_sys(balance));

    // And she can top herself up; what she buys is on top of what is left.
    buy_fuel(&chain, token, alice, alice, 10_0000).get()?;
    let topped_up = get_user_resources(&chain, alice, &auth_alice)?
        .balance
        .quantity
        .value;
    assert!(topped_up > balance && topped_up < balance + 10_0000);

    chain.finish_block();
    assert!(
        check_disk_invariant("end of metering", &chain),
        "disk accounting invariant violated"
    );

    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_systems_writes_are_bytes_nobody_paid_for(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    setup_enable_billing(&chain, token)?;

    // Both readings are of one state, the head's, with no block being
    // made: a query answers from the head and a scan of the rows reads
    // the block being made, so with a block open the scan has the removals
    // of that block's start already and the query does not have them yet.
    chain.finish_block();
    let disk_before = get_disk_state(&chain);
    let records_before = super::helpers::transaction_record_rows(&chain);

    // THE START OF A BLOCK STORES NOTHING AND FREES NOTHING: the rows of
    // applied transactions are removed by later transactions, not by the
    // block (gofractally/psibase#2512).
    chain.start_block();
    chain.finish_block();
    let disk_idle = get_disk_state(&chain);
    assert_eq!(
        super::helpers::transaction_record_rows(&chain),
        records_before
    );
    assert_eq!(disk_idle.remaining_capacity, disk_before.remaining_capacity);
    assert_eq!(disk_idle.unpaid, disk_before.unpaid);

    // THE SYSTEM'S WRITES IN A TRANSACTION have no payer. Even while
    // billing is enabled they move the bytes left and the count of unpaid
    // bytes, and no account and no collateral. Here they are the record of
    // the transaction and nothing else: its own row in transact's table,
    // a key of 23 bytes and a value of 12 (35: counted 51,
    // gofractally/psibase#2509), and the rows of expired transactions it
    // removes first, up to two, each counted the same when it was
    // written. Every transaction before this one has expired by now and
    // more than two of their rows stand, so two rows go and one comes: 51
    // freed.
    chain.start_block_after(MicroSeconds::from_ticks(15_000_000));
    let records = super::helpers::records(&chain);
    // (The producer account has fuel, and bob holds the token: the
    // transfer stores nothing of its own BUT ITS ENTRY IN THE TOKEN
    // SERVICE'S HISTORY LOG, which is the sender's to pay for.)
    let bob = account!("bob");
    let sent = send(&chain, token, PRODUCER_ACCOUNT, bob, 1_0000);
    sent.get()?;
    let settled = sent
        .trace
        .storage_settled()
        .expect("the transaction was settled");
    let user = settled.user.objectiveAdded as i128 - settled.user.objectiveRemoved as i128;
    println!(
        "a transfer while billing is on: user {user}, system {:?}",
        settled.system
    );
    assert_eq!(
        records.changed(&chain),
        (2, 1),
        "two expired rows removed, its own written"
    );
    assert_eq!(super::helpers::TRANSACTION_RECORD, 51);
    assert_eq!(
        (
            settled.system.objectiveAdded,
            settled.system.objectiveRemoved
        ),
        (51, 2 * 51)
    );
    assert_eq!(
        system_writes(&records, &chain, &sent.trace),
        Vec::<i64>::new()
    );
    assert_eq!(super::helpers::stored_after(&sent.trace), 0);
    assert_eq!(user, i128::from(super::helpers::TRANSFER_LOG));
    chain.finish_block();

    let disk_after = get_disk_state(&chain);
    let records_after = super::helpers::transaction_record_rows(&chain);
    let records_freed = (super::helpers::rows_bytes(&records_before)
        - super::helpers::rows_bytes(&records_after)) as i128;
    assert_eq!(records_freed, 51);
    let freed_bytes =
        disk_after.remaining_capacity as i128 - disk_before.remaining_capacity as i128;
    assert_eq!(
        freed_bytes, records_freed,
        "Expected the rows of transaction records freed by the transaction's system writes, got {}",
        freed_bytes,
    );
    assert_eq!(
        (disk_before.unpaid - disk_after.unpaid) as i128,
        records_freed,
        "such a byte freed again moves the count the other way"
    );
    assert_eq!(
        disk_after.collateral.quantity.value,
        disk_before.collateral.quantity.value
    );
    // (51 bytes of 499 GB: under a unit of the price per MB.)
    assert!(disk_after.spot_price.quantity.value <= disk_before.spot_price.quantity.value);

    chain.finish_block();
    assert!(
        check_disk_invariant(
            "end of the_systems_writes_are_bytes_nobody_paid_for",
            &chain
        ),
        "disk accounting invariant violated"
    );

    Ok(())
}

// Settling a transaction moves no tokens: its cost comes off its payer's
// credit. The fees it collects are counted as owed to the fee receiver, out of
// what the resource service holds; `pay_fees`, which anybody may send, pays
// them into the escrow held for the receiver, who withdraws from it.
// Settlement allocates nothing: what it writes are fixed-size fields of rows
// that exist. The one row that is made for a payer is its credit row, on the
// system account, in the transaction that first takes its escrow.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn fees_are_owed_at_settlement_and_paid_on_request(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    let bob = account!("bob");
    let owed = |receiver: AccountNumber| -> Result<u64, psibase::Error> {
        // Asked as the receiver itself, as a read with no transaction.
        Ok(psio::from_pssz::<Quantity>(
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
        .value)
    };

    // The transaction that enables billing is the first to be settled: its
    // payer's escrow is taken, and the one thing allocated on the system
    // account is that payer's credit row.
    let row_bytes = |account: AccountNumber| {
        super::helpers::account_row_bytes(&chain, &account_row(&chain, account).unwrap())
    };
    let enabling = setup_enable_billing(&chain, token)?;
    // (That payer's escrow is taken at settlement: billing was off when
    // the transaction began. So its row is made after the reading
    // `Transact` gives settlement, and is told for the capacity curve at
    // the transaction's end, not as part of what the system stored while
    // it ran.)
    assert_eq!(enabling, Vec::<i64>::new());
    assert_eq!(row_bytes(PRODUCER_ACCOUNT), 206); // (a key of 19 bytes and a value of 110: 129 + 12 + 65)
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, FEES, 1_000_0000).get()?;

    // The same for alice's first transaction; and then no transaction
    // allocates anything there, whether it only pays fees or also writes
    // rows.
    let records = super::helpers::records;
    let before = records(&chain);
    let first = send(&chain, token, alice, bob, 1);
    first.get()?;
    // (Her escrow is taken by a transfer of the billing service's own,
    // whose log entry is stored on the system's account too.)
    assert_eq!(
        system_writes(&before, &chain, &first.trace),
        vec![row_bytes(alice), super::helpers::TRANSFER_LOG]
    );
    let before = records(&chain);
    let transfer = send(&chain, token, alice, bob, 1);
    transfer.get()?;
    assert_eq!(
        system_writes(&before, &chain, &transfer.trace),
        Vec::<i64>::new()
    );
    let before = records(&chain);
    let writes_disk =
        Wrapper::push_from(&chain, alice).conf_buffer(Some(crate::tables::tables::BufferConfig {
            threshold_percent: 0,
            capacity: 0,
        }));
    writes_disk.get()?;
    assert_eq!(
        system_writes(&before, &chain, &writes_disk.trace),
        Vec::<i64>::new()
    );

    // The fees are owed, and nothing has been paid yet.
    let collected = owed(FEES)?;
    assert!(collected > 0);
    assert_eq!(fees_held(&chain, token, FEES), 0);

    // Anybody has them paid: one transfer, into the receiver's escrow. Alice's
    // own transaction is settled after it, so its fees are owed again.
    let before = records(&chain);
    let paying = Wrapper::push_from(&chain, alice).pay_fees();
    paying.get()?;
    assert_eq!(
        system_writes(&before, &chain, &paying.trace),
        Vec::<i64>::new()
    );
    let paid = fees_held(&chain, token, FEES);
    // Exactly what was owed: asking what is owed is a read as the receiver
    // and costs nothing. (When the question was a pushed transaction its own
    // fees were added between the answer and the payment.)
    assert_eq!(paid, collected, "{paid} paid of {collected} owed before");
    let owed_again = owed(FEES)?;
    assert!(owed_again > 0 && owed_again < collected);
    // With nothing owed, it does nothing.
    assert_eq!(own_balance(&chain, token, FEES), 0);

    // The receiver takes part of what was paid, then the rest. Nobody else can.
    let withdraw = |who: AccountNumber, amount: u64| {
        super::helpers::moved(Tokens::push_from(&chain, who).transfer(
            token,
            fees_address(FEES),
            Address::own(who),
            amount.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        ))
    };
    assert_error(withdraw(alice, 1), "");
    withdraw(FEES, 1).get()?;
    assert_eq!(own_balance(&chain, token, FEES), 1);
    withdraw(FEES, paid - 1).get()?;
    assert_eq!(own_balance(&chain, token, FEES), paid);

    // A receiver that turns the token away is paid all the same: what its
    // trustee puts in an escrow lands whatever its state.
    Tokens::push_from(&chain, FEES)
        .setState(token, psibase::services::tokens::STATE_REJECT)
        .get()?;
    assert_error(send(&chain, token, alice, FEES, 1), "");
    Wrapper::push_from(&chain, alice).pay_fees().get()?;
    assert!(fees_held(&chain, token, FEES) > 0);

    chain.finish_block();
    assert!(check_disk_invariant("fees owed and paid", &chain));
    Ok(())
}

// A named reserve is not kept when it is empty: neither its escrow, which
// goes when it is taken into the reserve's credit, nor its credit row, which
// goes when a transaction takes the credit's last unit. Both are freed on the
// system account, as the credit row was written on it.
//
// (CHANGED for gofractally/psibase#2408. This test was
// `settlement_empties_a_named_reserve`: settlement took the transaction's
// cost out of the reserve's escrow, and the escrow's row went with its last
// unit. A reserve's escrow is now taken whole when the reserve is first billed
// to, so it is the credit row that reaches zero.)
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_named_reserve_leaves_no_row_when_it_is_used_up(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    setup_enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;

    let games = fuel_address(alice, Some("games"));
    let top_up = |amount: u64| {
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

    // Alice moves the billing of her transaction to the reserve: what it
    // costs from then on (the record of the transaction, its CPU time) is
    // charged there. What that comes to is found by trying: the reserve is
    // set to a guess, and the guess corrected by what was left over, or raised
    // when it was not enough, until a transaction takes exactly what is there.
    let quote = |bytes: u64| -> Result<u64, psibase::Error> {
        let vserver = Wrapper::push_from(&chain, PRODUCER_ACCOUNT);
        Ok(vserver.get_disk_cost(bytes).get()?.value + vserver.get_cpu_cost(1).get()?.value)
    };
    // (What the token service's rows are billed as, in all: the escrow's
    // row is the one that goes when a reserve's escrow is taken whole.)
    // (The address rows are the token service's table 3. A TRANSFER ALSO
    // WRITES ITS ENTRY IN THE TOKEN SERVICE'S HISTORY LOG, tables 100 to
    // 104, in the same state: counted apart.)
    let tokens_table_bytes = |table: u16| {
        super::helpers::rows_bytes(&super::helpers::rows_under(
            &chain,
            &psio::to_key(&(Tokens::SERVICE, table)),
        ))
    };
    let tokens_rows_bytes = || tokens_table_bytes(3);
    let tokens_log_bytes = || (100u16..=104).map(tokens_table_bytes).sum::<i64>();
    let mut guess = quote(super::helpers::TRANSACTION_RECORD as u64)?;
    let mut emptied = None;

    // WHAT A TRY COSTS THE RESERVE IS A PRICE, AND NO TRY IS STOPPED BY THE
    // CLOCK. (A transaction's time limit is the CPU its payer's fuel
    // affords, at most a block's, and 5 ms: on the clock. The reserve paid
    // for the CPU alone, at one unit a millisecond: a reserve that held
    // what the transaction took held a few units, the limit was a few
    // milliseconds more than the 5, and on a busy machine the node said
    // "transaction timed out" before the service could refuse; and what a
    // transaction took was what the clock said that time.) Two settings:
    //
    // * The billable unit of CPU is a block's CPU: whatever time a
    //   transaction takes, it is billed one unit.
    // * Alice has her billing kept in the history, and the price of a
    //   record is the first guess: the reserve pays it for each
    //   transaction billed to it.
    //
    // So a transaction costs the reserve the price of a record and one unit
    // of CPU, whenever it runs. The first guess is short of that by the
    // unit of CPU, and is refused for it; and a reserve that holds any
    // guess affords a block's CPU (held below), so the limit is a block's.
    let block_cpu_ns = {
        use psibase::Table;
        chain
            .open::<_, crate::tables::tables::NetworkSpecsTable>()
            .get_index_pk()
            .get(&())
            .expect("network specs")
            .cpu_ns
    };
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .cpu_min_unit(block_cpu_ns)
        .get()?;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_billing_params(guess.into(), 0)
        .get()?;
    Wrapper::push_from(&chain, alice)
        .set_billing_events(psibase::services::virtual_server::BILLING_HISTORY)
        .get()?;
    let cpu_unit = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_cpu_cost(1)
        .get()?
        .value;
    assert_eq!(cpu_unit, super::helpers::block_cpu_cost(&chain));
    assert!(cpu_unit > 0 && guess >= cpu_unit);
    let (record, mut refused) = (guess, 0);

    for _ in 0..30 {
        Wrapper::push_from(&chain, alice)
            .del_res_sub("games".to_string())
            .get()?;
        assert!(reserve_row(&chain, alice, "games").is_none());
        top_up(guess)?;
        let (tokens_rows, tokens_log) = (tokens_rows_bytes(), tokens_log_bytes());
        let before = super::helpers::records(&chain);
        let billed = Wrapper::push_from(&chain, alice).bill_to_sub("games".to_string());
        if billed.trace.error.is_some() {
            assert_error(billed, "alice.games has insufficient resource balance");
            // Refused whole: the reserve still waits in its escrow.
            assert_eq!(escrow_balance(&chain, token, games.clone()), guess);
            refused += 1;
            guess += (guess / 50).max(1);
            continue;
        }
        // The reserve's escrow was taken whole, whatever the transaction cost.
        assert_eq!(escrow_balance(&chain, token, games.clone()), 0);
        let left = credit_of(&chain, alice, Some("games"));
        if left == 0 {
            emptied = Some((
                system_writes(&before, &chain, &billed.trace),
                super::helpers::stored_after(&billed.trace),
                tokens_rows - tokens_rows_bytes(),
                tokens_log_bytes() - tokens_log,
            ));
            break;
        }
        guess -= left;
    }
    let (writes, after, escrow_row, log_rows) =
        emptied.expect("no transaction took exactly what the reserve held");
    // What the reserve's row of fuel is billed as (it is not there now).
    let credit_row = super::helpers::table_row_bytes::<_, crate::tables::tables::CreditTable>(
        &chain,
        &crate::tables::tables::Credit {
            account: alice,
            reserve: psibase::services::virtual_server::res_sub_tag("games"),
            credit: 0,
        },
    );
    println!("system writes, reserve used up: {writes:?}, after settlement {after}; the reserve's row is {credit_row} billed bytes, its escrow's row in tokens {escrow_row}, the log rows of the transfer that took it {log_rows}");
    assert!(credit_row > 0 && escrow_row > 0 && log_rows > 0);
    // Its credit row written and its escrow's row freed by the transfer
    // that took it, both on the system's account while the transaction
    // ran: the net is the difference of the two rows' figures (they were
    // a row each of one least cost, and no net, before
    // gofractally/psibase#2509). And the credit row freed again at
    // settlement, which `Transact` tells for the capacity curve after it
    // (gofractally/psibase#2437: it was three notices of a write, +, -
    // and -).
    // (And the log rows of that transfer, which the token service writes
    // in its own state: the system's too, here.)
    assert_eq!(writes, vec![credit_row - escrow_row + log_rows]);
    assert_eq!(after, -credit_row);
    assert!(
        reserve_row(&chain, alice, "games").is_none(),
        "an empty reserve kept its row"
    );
    // What it took is the price, to the unit; and the one try that was
    // short of it, the first, was refused.
    assert_eq!((guess, refused), (record + cpu_unit, 1));

    // The next deposit opens it again, paid for by whoever makes it.
    top_up(7)?;
    assert_eq!(escrow_balance(&chain, token, games), 7);

    chain.finish_block();
    assert!(check_disk_invariant("emptied reserve", &chain));
    assert!(super::credit::holds_what_it_owes(&chain, token));
    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn settlement_exhausts_resource_buffer(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    Wrapper::push_from(&chain, alice)
        .conf_buffer(Some(crate::tables::tables::BufferConfig {
            threshold_percent: 0,
            capacity: 0,
        }))
        .get()?;
    setup_enable_billing(&chain, token)?;

    // Charge exactly alice's fuel using the trusted CPU-usage notification,
    // while the funded producer pays the transaction's ordinary CPU/network/disk
    // costs. This avoids depending on a measured execution time to hit zero
    // exactly. Her escrow is taken when the charge finds her credit short; a
    // fuel escrow and an account's credit row are kept when they are empty, so
    // settlement frees nothing, and the next purchase finds them.
    for _ in 0..2 {
        let cost = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_cpu_cost(1)
            .get()?;
        assert!(cost.value > 0);
        buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, cost.value).get()?;

        let charged = chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, services::transact::Wrapper::SERVICE)
            .useCpuSys(alice, 1, 0);
        charged.get()?;
        assert_eq!(fuel_of(&chain, alice).value, 0);
    }

    // One unit more than she has is refused.
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, services::transact::Wrapper::SERVICE)
            .useCpuSys(alice, 1, 0),
        "alice has insufficient resource balance",
    );

    chain.finish_block();
    assert!(check_disk_invariant(
        "exhausted resource buffer settlement",
        &chain
    ));
    Ok(())
}

// End to end: alice starts with only what her transaction's bytes cost and a
// little CPU, buys fuel in her first action (a plain transfer into her fuel
// escrow, of which the resource service is told nothing) and then does work
// the purchase pays for. What she bought is taken into her credit when she
// says so (`refresh_res`), and would be at the end of the transaction if she
// did not.
//
// The CPU limit is the one thing set ahead of the work, from her credit when
// the transaction started; `refresh_res` after the transfer raises
// it (see tests/billed_balance.rs for which balance the limit follows). This
// cannot show the limit rising by timing: at current prices the cost of
// storing one byte buys most of a second of CPU.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn resources_bought_in_a_transaction_pay_for_the_rest_of_it(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    let bob = account!("bob");
    // No automatic refill: alice has exactly what is bought for her.
    Wrapper::push_from(&chain, alice)
        .conf_buffer(Some(crate::tables::tables::BufferConfig {
            threshold_percent: 0,
            capacity: 0,
        }))
        .get()?;
    let purchase: Quantity = 1_000_0000u64.into();
    setup_enable_billing(&chain, token)?;

    // The work: enough transfers to take many times the starting allowance.
    const TRANSFERS: usize = 40;
    const STARTING_CPU_NS: u64 = 5_000_000; // 5 ms, plus the service's leeway
    let build = |with_purchase: bool| {
        let memo: psibase::Memo = "".into();
        let mut actions = Vec::new();
        if with_purchase {
            actions.push(Tokens::pack_from(alice).transfer(
                token,
                Address::own(alice),
                fuel_address(alice, None),
                purchase,
                memo.clone(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            ));
            actions.push(Wrapper::pack_from(alice).refresh_res());
        }
        for _ in 0..TRANSFERS {
            actions.push(Tokens::pack_from(alice).transfer(
                token,
                Address::own(alice),
                Address::own(bob),
                Quantity::from(1u64),
                memo.clone(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            ));
        }
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        chain.fill_tapos(&mut trx, 2);
        SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(psio::to_pssz(&trx)),
            proofs: vec![],
            subjectiveData: None,
        }
    };
    // Give alice what the transaction's bytes cost and a little CPU: far less
    // than the work costs.
    let trx = build(true);
    let net = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_net_cost(psio::to_pssz(&trx).len() as u64)
        .get()?;
    let cpu = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_cpu_cost(STARTING_CPU_NS)
        .get()?;
    println!("starting balance: net {} + cpu {}", net.value, cpu.value);
    let start = net.value + cpu.value;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, start).get()?;

    // With the purchase as its first action it runs to the end.
    let trace = chain.push(&build(true));
    println!("with the purchase: {:?}", trace.error);
    assert!(
        trace.error.is_none(),
        "a transaction that bought resources in its first action did not complete: {}",
        trace.error_text().unwrap_or_default()
    );
    let left = fuel_of(&chain, alice).value;
    assert!(
        left > start && left < start + purchase.value,
        "the purchase was not what paid: {left} left of {start} + {}",
        purchase.value
    );
    chain.finish_block();
    assert!(check_disk_invariant("fuel bought mid-transaction", &chain));
    Ok(())
}

// A named reserve is the same fuel escrow with a tag derived from its name.
// Whoever pays into it does so with a transfer; its owner bills a transaction
// to it, and empties it into the main fuel.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn named_reserves(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    setup_enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;

    let games = fuel_address(alice, Some("games"));
    // A reserve's tag is made from its name: never "no tag", the same
    // for the same name, and another for another name.
    assert!(!games.tag.is_none());
    assert_eq!(games.tag, fuel_address(alice, Some("games")).tag);
    assert_ne!(games.tag, fuel_address(alice, Some("other")).tag);
    // Anybody pays into it.
    Tokens::push_from(&chain, PRODUCER_ACCOUNT)
        .transfer(
            token,
            Address::own(PRODUCER_ACCOUNT),
            games.clone(),
            500_0000u64.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    let before = fuel_of(&chain, alice).value;

    // Its owner returns it to the main fuel: all of it arrives (alice pays for
    // the transaction from the same fuel).
    Wrapper::push_from(&chain, alice)
        .del_res_sub("games".to_string())
        .get()?;
    let after = fuel_of(&chain, alice).value;
    assert!(
        after > before && after < before + 500_0000,
        "{before} then {after}"
    );
    // The reserve is empty; emptying it again does nothing.
    Wrapper::push_from(&chain, alice)
        .del_res_sub("games".to_string())
        .get()?;

    chain.finish_block();
    assert!(check_disk_invariant("named reserves", &chain));
    Ok(())
}

// Bytes stored: all there is, less what is left and what accounts hold
// reserved and unused
fn disk_consumed(chain: &psibase::Chain) -> u64 {
    let disk = get_disk_state(chain);
    disk.max_capacity - disk.remaining_capacity - disk.reserved
}

/// EVERY BYTE THERE IS IS COUNTED: what every row of the objective
/// databases is billed as (the node's own rows apart,
/// `crate::NODE_OWN_NATIVE_TABLES`: the node writes them itself, outside
/// every transaction's count), WITH WHAT THE CODE STORED AFTER THE BOOT
/// IS COUNTED OVER ITS BYTES ([`code_over_count`]), is the capacity less
/// what is left and what is reserved. An equality, to the byte.
pub(super) fn check_disk_invariant(label: &str, chain: &psibase::Chain) -> bool {
    disk_invariant_delta(label, chain) == 0
}

thread_local! {
    /// The keys of the rows of stored code of a chain AS BOOTED: the chain
    /// every test here starts from, before the packages it names are
    /// installed (`Chain::test_chain`, which the test macro installs
    /// into). Read once, from a fresh one.
    static CODE_ROWS_AT_BOOT: std::collections::BTreeSet<Vec<u8>> =
        code_rows(&psibase::Chain::test_chain()).into_iter().collect();
}

/// The keys of the rows of stored code: native table 3.
fn code_rows(chain: &psibase::Chain) -> Vec<Vec<u8>> {
    chain
        .database_rows(DbId::Native)
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| crate::native_table_of(key) == Some(psibase::CODE_BY_HASH_TABLE))
        .collect()
}

/// WHAT THE CODE STORED AFTER THE BOOT IS COUNTED OVER ITS BYTES, in all,
/// read from the rows (doc/consensus/storage-billing.md, "A row of stored
/// code").
///
/// The node counts the write of a row of stored code as the larger of the
/// row's length and 4 times what its code inflates to (the compiled form a
/// node keeps is about that), where the scan of the invariant counts the
/// bytes that are stored. The service's `init` counted the code that was
/// there by its length, as the scan does: what a chain starts with is
/// nobody's bill. Every package of a default boot has its code stored
/// before `init` runs. So "consumed" stands above the scan by exactly
/// this: for each code row that the chain as booted does not have, what
/// the node counted for it less what the row costs by its stored length.
/// Counted, and paid only where the transaction that stored the code had
/// a payer: a package a test names beyond the default boot is installed
/// after the boot with nobody to pay, so its count is on the curve as
/// bytes nobody paid for.
///
/// What it cannot see: a code row that was stored after the boot and has
/// gone again. Such a row is never counted as removed, so "consumed"
/// keeps all that was counted for it while no row is left to read. No
/// test here removes code; one that did would fail the invariant by that
/// row's whole count.
pub(super) fn code_over_count(chain: &psibase::Chain) -> u64 {
    code_rows_since_boot(chain)
        .iter()
        .map(|key| {
            let stored = chain
                .kv_get_bytes(DbId::Native, key)
                .expect("a row of stored code");
            let row: psibase::CodeByHashRow = psio::from_pssz(&stored).expect("a code row");
            let cost = |value: u64| psibase::storage_cost(key.len() as u64, value);
            let length = stored.len() as u64;
            cost(length.max(4 * u64::from(row.inflatedSize))) - cost(length)
        })
        .sum()
}

/// The keys of the rows of stored code that the chain has and the chain
/// as booted has not.
fn code_rows_since_boot(chain: &psibase::Chain) -> Vec<Vec<u8>> {
    CODE_ROWS_AT_BOOT.with(|at_boot| {
        code_rows(chain)
            .into_iter()
            .filter(|key| !at_boot.contains(key))
            .collect()
    })
}

thread_local! {
    /// The native rows at the invariant's previous look (key -> size of
    /// the value) and that look's label: what a failure is told against.
    static NATIVE_ROWS_BEFORE: std::cell::RefCell<Option<(String, std::collections::BTreeMap<Vec<u8>, usize>)>> =
        const { std::cell::RefCell::new(None) };
}

/// For a failure of the invariant: every row of the native database whose
/// cost is not what it was at the previous look, by its table, so a row
/// the node writes on its own that `NODE_OWN_NATIVE_TABLES` does not name
/// shows itself by name and not as a bare delta. (A row of a counted table
/// that a transaction wrote is listed too: the scan cannot tell who wrote.
/// The previous look is another test's chain when this is a test's first.)
fn print_native_changes(
    label: &str,
    before: &Option<(String, std::collections::BTreeMap<Vec<u8>, usize>)>,
    now: &std::collections::BTreeMap<Vec<u8>, usize>,
) {
    let cost =
        |key: &[u8], value: usize| psibase::storage_cost(key.len() as u64, value as u64) as i128;
    let hex = |key: &[u8]| key.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let whose = |key: &[u8]| {
        if crate::is_node_own_row(key) {
            "the node's own, left out"
        } else {
            "counted"
        }
    };
    let table = |key: &[u8]| crate::native_table_of(key).map_or("?".to_string(), |t| t.to_string());
    println!("[{label}] the node's own rows now:");
    for (key, value) in now.iter().filter(|(key, _)| crate::is_node_own_row(key)) {
        println!(
            "    native table {} key {} value {} bytes, cost {}",
            table(key),
            hex(key),
            value,
            cost(key, *value)
        );
    }
    let Some((then, before)) = before else {
        println!("[{label}] no earlier look to tell the native rows' changes against");
        return;
    };
    println!("[{label}] native rows whose cost changed since [{then}]:");
    let mut counted = 0i128;
    let mut own = 0i128;
    let mut line = |key: &[u8], old: Option<usize>, new: Option<usize>| {
        let (was, is) = (
            old.map_or(0, |v| cost(key, v)),
            new.map_or(0, |v| cost(key, v)),
        );
        if was == is {
            return;
        }
        if crate::is_node_own_row(key) {
            own += is - was
        } else {
            counted += is - was
        }
        // (a code-by-hash row's key is long: its start is enough)
        let shown = if key.len() > 24 {
            format!("{}..({} bytes)", hex(&key[..24]), key.len())
        } else {
            hex(key)
        };
        println!(
            "    native table {} key {shown} value {:?} -> {:?} bytes, cost {was} -> {is} ({:+}) [{}]",
            table(key), old, new, is - was, whose(key),
        );
    };
    for (key, old) in before {
        line(key, Some(*old), now.get(key).copied());
    }
    for (key, new) in now.iter().filter(|(key, _)| !before.contains_key(*key)) {
        line(key, None, Some(*new));
    }
    println!("    in all: counted tables {counted:+}, the node's own tables {own:+}");
}

/// What is stored, with what the code stored after the boot is counted
/// over its bytes, less what the curve says is consumed.
fn disk_invariant_delta(label: &str, chain: &psibase::Chain) -> i128 {
    // (Each row as the node counts it: `psibase::storage_cost`.)
    let billed = |key: usize, value: usize| psibase::storage_cost(key as u64, value as u64);
    let rows: std::collections::BTreeMap<Vec<u8>, usize> =
        chain.database_rows(DbId::Native).into_iter().collect();
    let all_native: u64 = rows
        .iter()
        .map(|(key, value)| billed(key.len(), *value))
        .sum();
    // The node's own rows are outside "consumed": the one list of them is
    // the service's, which leaves them out of its prealloc the same way.
    let node_own: u64 = rows
        .iter()
        .filter(|(key, _)| crate::is_node_own_row(key))
        .map(|(key, value)| billed(key.len(), *value))
        .sum();
    let service = chain.database_usage_as(DbId::Service, billed);

    let scanned_bytes = all_native - node_own + service;
    // The one place the count and the stored bytes are meant to differ.
    let code_over = code_over_count(chain);

    let svc_consumed = disk_consumed(chain);

    let delta = scanned_bytes as i128 + code_over as i128 - svc_consumed as i128;
    let before = NATIVE_ROWS_BEFORE.with(|b| b.replace(Some((label.to_string(), rows.clone()))));
    if delta != 0 {
        println!(
            "[{label}] scanned={} (native={} + service={} - the node's own rows={}) + code stored after the boot, counted over its bytes={} == consumed={}, delta={}",
            fmt_num(scanned_bytes),
            fmt_num(all_native),
            fmt_num(service),
            fmt_num(node_own),
            fmt_num(code_over),
            fmt_num(svc_consumed),
            delta,
        );
        print_native_changes(label, &before, &rows);
    }
    delta
}

// Full-database accounting invariant test
//
// The core invariant: every byte written to the service + native db is
// either part of the prealloc baseline measured at init, or was written
// after that baseline was measured and therefore is tracked by the disk
// billing system.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn disk_accounting_invariant(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.finish_block();
    // Both forms of key of the deployment tree are the node's own rows,
    // whether or not the tester that runs this keeps the tree (the tester
    // written in C++ does not yet). The code rows stay billable.
    assert!(crate::is_node_own_row(&psio::to_key(
        &psibase::recent_block_key(3)
    )));
    assert!(crate::is_node_own_row(&psio::to_key(&(
        psibase::DEPLOYMENT_TABLE,
        0u8
    ))));
    assert!(crate::is_node_own_row(&psio::to_key(&(
        psibase::DEPLOYMENT_TABLE,
        1u8,
        64u8,
        1u64
    ))));
    assert!(!crate::is_node_own_row(&psio::to_key(&psibase::code_key(
        account!("vrfy-svc")
    ))));
    let after_boot = check_disk_invariant("after boot", &chain);
    // (Both packages this test names are of the default boot: no code is
    // stored after it until the upload below.)
    assert_eq!(code_rows_since_boot(&chain).len(), 0);

    // Test a few actions that exercise edge-case paths in database writes, namely those
    // cases where a table is written to by both native and a service.

    // The status row is written by native internally during an isVerify service upload.
    // The service is never called, but its code is checked when it is stored: the
    // module here has the entry point of doc/consensus/host-api.md, section 9, with
    // empty bodies (wat2wasm; the node refuses `called` of the old type (i64, i64)
    // when the code is set):
    // (module (memory (export "memory") 1)
    //         (func (export "start") (param i64))
    //         (func (export "called") (param i64 i64 i64 i32 i32))
    //         (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024))
    chain.deploy_service_with_flags(
        account!("vrfy-svc"),
        b"\0asm\x01\0\0\0\
          \x01\x12\x03\x60\x01\x7e\0\x60\x05\x7e\x7e\x7e\x7f\x7f\0\x60\x01\x7f\x01\x7f\
          \x03\x04\x03\0\x01\x02\
          \x05\x03\x01\0\x01\
          \x07\x2b\x04\x06memory\x02\0\x05start\0\0\x06called\0\x01\x0dpsibase_alloc\0\x02\
          \x0a\x0d\x03\x02\0\x0b\x02\0\x0b\x05\0\x41\x80\x08\x0b",
        psibase::CodeRow::IS_VERIFY,
    )?;
    chain.finish_block();
    // THE CODE'S ROW IS COUNTED BY MORE THAN ITS BYTES
    // (doc/consensus/storage-billing.md, "A row of stored code"). By the
    // owner's rule the transaction that stores code is counted 4 times
    // what the code inflates to, where that is more than the row's own
    // length (the compiled form a node keeps is about that); the scan
    // counts the bytes that are stored. (Counted, and here paid by nobody:
    // billing is not enabled in this test, so the count goes on the curve
    // as bytes nobody paid for.) So "consumed" stands above the scan
    // by exactly the difference of the two figures for the row this upload
    // wrote: `code_over_count` reads it from the row itself, and the
    // invariant holds it to the byte, so a row that is counted otherwise
    // fails this. The upload is the only code stored since the boot (one
    // new row of code, held below), so
    // the figure is this one row's, and it is not nothing. (And "consumed"
    // stays above for good: a code row that is removed later is never
    // counted as removed, so "consumed" keeps all that was counted for it
    // while the scan loses the row.) The binding of the code's id (native
    // table 31) is the node's own row and is outside both sides, as the
    // record of recent blocks is that every block here adds to
    // (`NODE_OWN_NATIVE_TABLES`).
    assert_eq!(code_rows_since_boot(&chain).len(), 1);
    let code_over = code_over_count(&chain);
    let isverify_delta = disk_invariant_delta("after isVerify service", &chain);
    println!(
        "the curve holds {code_over} more than the code's row is long: what it is counted over its bytes"
    );
    let after_isverify = code_over > 0 && isverify_delta == 0;

    // The status row is also written by the producer service when the
    // producers decide a change of their set
    // (gofractally/psibase#2484). The chain's one producer decides
    // alone: its proposal of the set, with the candidate that registered,
    // is the write. (Not `Chain::set_producers`: that finishes blocks
    // until the set is in force, and the row is read here while the set
    // is pending.)
    use psibase::services::producers;
    let prod2 = account!("prod2");
    chain.new_account(prod2)?;
    producers::Wrapper::push_from(&chain, prod2)
        .regCandidate(String::new(), psibase::Claim::default(), vec![])
        .get()?;
    producers::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .propose(producers::Change::Set {
            bft: false,
            producers: psio::pssz::BoundedList(vec![PRODUCER_ACCOUNT, prod2]),
        })
        .get()?;
    // What the producers' write grew the status row by, as the node
    // counted it: the row as the service left it (the node has not
    // written it since) against the same row without the pending
    // producers, which is all the service adds to it.
    let status_grew = {
        let key = psio::to_key(&psibase::status_key());
        let cost = |value: usize| psibase::storage_cost(key.len() as u64, value as u64) as i128;
        let written = chain
            .kv_get_bytes(DbId::Native, &key)
            .expect("the status row");
        let mut row: psibase::StatusRow = psio::from_pssz(&written).expect("a status row");
        assert!(
            row.consensus.next.is_some(),
            "the producers' service left a change pending"
        );
        row.consensus.next = None;
        cost(written.len()) - cost(psio::to_pssz(&row).len())
    };
    chain.finish_block();
    // THE OTHER PLACE THE CURVE AND THE STORE COME APART
    // (gofractally/psibase#2437). The status row is the node's own and
    // is outside "consumed" on both sides (`NODE_OWN_NATIVE_TABLES`);
    // but the producers' service writes it too, with the pending
    // producer set, and the node counts that write like any other: what
    // the row grew by in that write, as `storage_cost` has it, is
    // charged to the transaction and is on the curve, and nothing takes
    // it off when the node shrinks the row again without a count.
    // (`skipBilling`, which hid that one write, is gone with the notices
    // it skipped.) So "consumed" is over the scan by exactly that
    // growth, for each change of the producers. (What the code's row
    // above is counted over its bytes is still there, and the invariant
    // has it: `code_over_count`.)
    let producers_delta = disk_invariant_delta("after producer change", &chain);
    println!("the curve holds {} bytes of the status row's growth (the producers' write grew it by {status_grew})", -producers_delta);
    let after_producers = status_grew > 0 && producers_delta == -status_grew;

    // Verify invariant holds
    if !after_boot {
        println!("disk accounting invariant violated: after_boot={after_boot}",);
    }
    if !after_isverify {
        println!("disk accounting invariant violated: after_isverify={after_isverify}");
    }
    if !after_producers {
        println!("disk accounting invariant violated: after_producers={after_producers}");
    }
    assert!(
        after_boot && after_isverify && after_producers,
        "disk accounting invariant violated"
    );

    Ok(())
}

#[psibase::test_case(packages("VirtualServer", "StagedTx", "Invite", "Credentials"))]
fn invites(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let invite = invite::Wrapper::SERVICE;
    let cred_sys = credentials::CREDENTIAL_SENDER;
    let token_prod = chain.login(PRODUCER_ACCOUNT, Wrapper::SERVICE)?;

    let token = initial_setup(&chain)?;
    setup_enable_billing(&chain, token)?;

    // The default leeway isn't enough in a debug build
    // Add some resources to the cred-sys account so we
    // don't time out before switching over to the invite's
    // subaccount.
    let min_resource_buffer = get_user_resources(&chain, PRODUCER_ACCOUNT, &token_prod)?
        .bufferCapacity
        .quantity
        .value;
    buy_fuel(
        &chain,
        token,
        PRODUCER_ACCOUNT,
        cred_sys,
        min_resource_buffer,
    )
    .get()?;

    // Create the invite
    let (public_key, private_key) = psibase::generate_keypair()?;
    let invite_id: u32 = rand::rng().random();
    let min_cost = get_invite_cost(&chain, 1, &token_prod)?;
    let min_cost = Decimal::from_str(&min_cost).unwrap().quantity;
    assert!(min_cost.value > 0, "Cost of an invite should be > 0");

    // The inviter pays into its deposit with the invite service, which the
    // invite draws on: part goes to the invite's credential, whose reserve
    // pays for the transaction that creates the account, and part is held
    // for the new account's fuel.
    invite::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .openDeposits()
        .get()?;
    Tokens::push_from(&chain, PRODUCER_ACCOUNT)
        .transfer(
            token,
            Address::own(PRODUCER_ACCOUNT),
            Address::held(invite, PRODUCER_ACCOUNT, invite::KIND_DEPOSIT),
            min_cost,
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    let inv_pubkey_der = pem::parse(public_key.trim())
        .map_err(|e| psibase::Error::new(e))?
        .into_contents();

    let fingerprint = psibase::sha256(&inv_pubkey_der);
    let payload = psio::to_pssz(&InvPayload {
        fingerprint: fingerprint.to_vec(),
        secret: "".to_string(),
    });

    invite::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .createInvite(invite_id, payload, 1, false, min_cost.into())
        .get()?;

    // Create an account using the invite
    let (new_public_key, _new_private_key) = psibase::generate_keypair()?;
    let new_pub_key_der = pem::parse(new_public_key.trim())
        .map_err(|e| psibase::Error::new(e))?
        .into_contents();

    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender: credentials::CREDENTIAL_SENDER,
            service: invite,
            method: MethodNumber::new(method_raw!("createAccount")),
            rawData: psio::to_pssz(&(
                account!("alicealice"),
                SubjectPublicKeyInfo(new_pub_key_der),
            ))
            .into(),
        }],
        // The claim names the code that checks the invite's key by the id
        // of that code, read from the chain: never the checker account's
        // number
        claims: vec![chain.key_claim(&inv_pubkey_der)],
    };
    chain.fill_tapos(&mut trx, 2);
    // (No need goes by the id the claim names: the budget is for the
    // verifier of the key's type.)
    let verifier = psibase::verifier_for(&inv_pubkey_der).unwrap();
    trx.tapos.claimBudget = chain.signature_budget(&[verifier]);
    let tx_packed = psio::to_pssz(&trx);
    let signing_key =
        SigningKey::from_pkcs8_pem(&private_key).map_err(|e| psibase::Error::new(e))?;
    // The key signs for the block the header names (the head), by its
    // whole id (gofractally/psibase#3275)
    let signature: Signature = signing_key
        .sign_prehash(&chain.signed_hash(&tx_packed))
        .map_err(|e| psibase::Error::new(e))?;
    // The verifiers only accept the low-S form.
    let signature = signature.normalize_s().unwrap_or(signature);
    let strx = SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(tx_packed),
        proofs: vec![signature.to_bytes().to_vec().into()],
        subjectiveData: None,
    };
    let trace = chain.push(&strx);
    if trace.error.is_some() {
        println!("{}", trace.error_text().unwrap());
        assert!(false, "Invite create acc fail");
    }

    chain.finish_block();
    assert!(
        check_disk_invariant("end of invites", &chain),
        "disk accounting invariant violated"
    );

    // Verify that the resource balance of cred_sys is untouched

    let cred_resources = fuel_of(&chain, cred_sys);
    assert_eq!(cred_resources.value, min_resource_buffer);

    // The new account has the fuel the invite held for it.
    let new_fuel = fuel_of(&chain, account!("alicealice"));
    // Nobody else is told an account's fuel (gofractally/psibase#2113).
    assert!(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_resources(account!("alicealice"))
            .get()
            .is_err(),
        "another account was told alicealice's fuel"
    );
    assert!(new_fuel.value > 0, "the invited account has no fuel");

    Ok(())
}

/// A transfer that asks for a merkle event goes through on a network that
/// bills. The event's tree is stored by the event indexer after the
/// transaction is settled, where nothing can be billed to a user: that
/// write is the system's (`Transact`, `saveEventMerkleRoot`). Without it
/// the transaction failed with "resource billing attempted during
/// end-of-tx settlement" (gofractally/psibase#2404).
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_transfer_proven_by_a_merkle_event_is_settled_like_any_other(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    setup_enable_billing(&chain, token)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    chain.finish_block();
    let proven = |flags: psibase::services::tokens::TransferFlags| {
        Tokens::push_from(&chain, alice).transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            5.into(),
            "".into(),
            vec![],
            flags,
            psibase::services::tokens::Terms::NONE,
        )
    };
    // Without a merkle event, and with one (flag 1), twice in one block
    // and again in the next.
    let plain = proven(psibase::services::tokens::TransferFlags::NONE);
    plain.get()?;
    // (Alice's first transaction took her escrow, and her credit row was
    // written on the system's account: not that one.)
    let before = super::helpers::records(&chain);
    let plain = proven(psibase::services::tokens::TransferFlags::NONE);
    plain.get()?;
    // A TRANSACTION WITH NO MERKLE EVENT WRITES NOTHING ON THE SYSTEM'S
    // ACCOUNT for the tree: the tree's row keeps its size, so the budget
    // the system write is given is not drawn on.
    assert_eq!(
        system_writes(&before, &chain, &plain.trace),
        Vec::<i64>::new()
    );
    assert_eq!(super::helpers::stored_after(&plain.trace), 0);
    let first = proven(psibase::services::tokens::TransferFlags::PROVE);
    first.get()?;
    // With one, what the system writes for it is the tree's growth, and
    // well inside the budget (`Transact`, `merkleTreeBudget`).
    let grown = super::helpers::stored_after(&first.trace);
    assert!(
        (0..=4096).contains(&grown),
        "the tree grew by {grown} billed bytes"
    );
    proven(psibase::services::tokens::TransferFlags::PROVE).get()?;
    chain.finish_block();
    proven(psibase::services::tokens::TransferFlags::PROVE).get()?;
    proven(psibase::services::tokens::TransferFlags::NONE).get()?;
    Ok(())
}

/// THE BILLING TOKEN'S ISSUER CANNOT HALT THE CHAIN (review of 16c1b1bbe,
/// B1). `init_billing` takes only a token that is never proxied and whose
/// issuer has given up, for good, taking from any address, freezing and
/// cancelling the issuance; so no account's action can block a
/// settlement: not a freeze of this service's balance, not a freeze of a
/// payer's fuel, not the issuer taking a payer's fuel, not its service
/// refusing a transfer, not a cancellation.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn billing_takes_only_a_token_whose_issuer_gave_up_freezing_and_taking(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::tokens::{Proxies, TokenSettings};
    const UNRECALLABLE: TokenSettings = TokenSettings::UNRECALLABLE;
    const UNFREEZABLE: TokenSettings = TokenSettings::UNFREEZABLE;
    const UNCANCELLABLE: TokenSettings = TokenSettings::UNCANCELLABLE;
    let token = initial_setup(&chain)?;
    Wrapper::push(&chain).init().get()?;
    chain.finish_block();
    let issuer = super::helpers::ISSUER;
    let precision = || psibase::services::token_types::Precision::new(4).unwrap();
    let refused = |other: u32| {
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
            .init_billing(FEES, other)
            .trace
            .error_text()
            .unwrap_or_default()
    };
    // EACH OF THE FOUR CHECKS, by a token that fails that one alone
    // (the settings unrecallable, unfreezable, uncancellable).
    for (given_up, says) in [
        (
            &[UNFREEZABLE, UNCANCELLABLE][..],
            "the billing token must be unrecallable",
        ),
        (
            &[UNRECALLABLE, UNCANCELLABLE],
            "the billing token must be unfreezable",
        ),
        (
            &[UNRECALLABLE, UNFREEZABLE],
            "the billing token must be uncancellable",
        ),
        (&[], "the billing token must be unrecallable"),
    ] {
        let other = Tokens::push_from(&chain, issuer)
            .create(precision(), 1_000_000u64.into())
            .get()?;
        for setting in given_up {
            Tokens::push_from(&chain, issuer)
                .setTokenConf(other, *setting)
                .get()?;
        }
        let said = refused(other);
        assert!(
            said.contains(says),
            "a token with only {given_up:?} given up: {said}"
        );
    }
    // A token that may be proxied (which keeps all three rights: the
    // token service lets it give none of them up) is refused as proxied.
    let proxied = Tokens::push_from(&chain, issuer)
        .createWith(
            precision(),
            1_000_000u64.into(),
            TokenSettings::ISSUER_SEES_ALL,
            Proxies::TRANSFER,
        )
        .get()?;
    let said = refused(proxied);
    assert!(
        said.contains("the billing token must not be proxied"),
        "{said}"
    );
    // Having given the proxy right up, and then the three rights, it is
    // a token like the first: nothing is left of what it could do.
    Tokens::push_from(&chain, issuer)
        .giveUpProxy(proxied, Proxies::TRANSFER)
        .get()?;
    assert!(refused(proxied).contains("the billing token must be unrecallable"));
    // A token that does not exist; an account that does not; a sender
    // that is not this service.
    assert!(
        refused(9_999).contains("Billing token not found"),
        "{}",
        refused(9_999)
    );
    let nobody = chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(account!("nobodyhere"), token);
    assert!(nobody
        .trace
        .error_text()
        .unwrap_or_default()
        .contains("Fee_receiver DNE"));
    assert_error(
        Wrapper::push_from(&chain, account!("alice")).init_billing(FEES, token),
        "Unauthorized",
    );
    // The one that is never proxied and gave all three up is taken.
    setup_enable_billing(&chain, token)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    for payer in [alice, bob, issuer] {
        buy_fuel(&chain, token, PRODUCER_ACCOUNT, payer, 1_000_0000).get()?;
    }
    chain.finish_block();
    // The issuer can freeze nothing: not this service's balance, not a
    // payer's fuel, not a payer's balance. Nor take from any of them.
    let issuer_as = Tokens::push_from(&chain, issuer);
    for address in [
        Address::own(Wrapper::SERVICE),
        fuel_address(alice, None),
        Address::own(alice),
    ] {
        assert_error(
            issuer_as.freeze(token, address.clone(), true),
            "token is unfreezable",
        );
        assert_error(
            super::helpers::moved(issuer_as.transfer(
                token,
                address,
                Address::own(issuer),
                1.into(),
                "".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            )),
            "not authorized",
        );
    }
    // Nobody else freezes anything either, and a payer cannot take its
    // fuel out or put a hold on settlement.
    for other in [alice, bob, PRODUCER_ACCOUNT] {
        assert_error(
            Tokens::push_from(&chain, other).freeze(token, Address::own(Wrapper::SERVICE), true),
            "only the token's owner",
        );
    }
    // And settlement goes on.
    send(&chain, token, alice, bob, 1).get()?;
    Ok(())
}

/// A PAYER MAY PLACE ITS OWN STANDING ORDER ON ITS FUEL (it is the row's
/// beneficiary): every transfer out of the escrow then emits a merkle
/// event. Billing's only transfer out of it is the one that takes it whole
/// into the payer's credit; it goes through all the same, on the main fuel
/// and on a named reserve.
///
/// (CHANGED for gofractally/psibase#2408: it was every settlement that
/// moved tokens out of the escrow. The settlements here move none.)
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_payer_with_a_standing_order_on_its_fuel_is_settled(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use super::helpers::token_calls;
    let token = initial_setup(&chain)?;
    setup_enable_billing(&chain, token)?;
    let (alice, bob) = (account!("alice"), account!("bob"));
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    chain.finish_block();
    let fuel = fuel_address(alice, None);
    Tokens::push_from(&chain, alice)
        .setOrder(token, fuel.clone(), true, None)
        .get()?;
    // More is bought for her, and she has it taken: the transfer that takes
    // it is proven.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 500_0000).get()?;
    let credit = credit_of(&chain, alice, None);
    let taking = Wrapper::push_from(&chain, alice).refresh_res();
    taking.get()?;
    assert_eq!(token_calls(&taking.trace), vec!["transfer".to_string()]);
    // The tree is stored after settlement. It is a small row, and every
    // byte it grows by is counted (gofractally/psibase#2509).
    let grown = super::helpers::stored_after(&taking.trace);
    assert!(
        (0..=4096).contains(&grown),
        "the tree grew by {grown} billed bytes"
    );
    assert_eq!(escrow_balance(&chain, token, fuel.clone()), 0);
    assert!(
        credit_of(&chain, alice, None) > credit,
        "what was bought is not in her credit"
    );
    send(&chain, token, alice, bob, 1).get()?;
    send(&chain, token, alice, bob, 1).get()?;
    chain.finish_block();
    send(&chain, token, alice, bob, 1).get()?;
    // A named reserve, with the order on it too.
    let games = fuel_address(alice, Some("games"));
    Tokens::push_from(&chain, alice)
        .transfer(
            token,
            Address::own(alice),
            games.clone(),
            500_0000u64.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    Tokens::push_from(&chain, alice)
        .setOrder(token, games.clone(), true, None)
        .get()?;
    let billed = Wrapper::push_from(&chain, alice).bill_to_sub("games".to_string());
    billed.get()?;
    assert_eq!(token_calls(&billed.trace), vec!["transfer".to_string()]);
    assert_eq!(escrow_balance(&chain, token, games), 0);
    let left = credit_of(&chain, alice, Some("games"));
    assert!(
        left > 0 && left < 500_0000,
        "the reserve was not charged: {left}"
    );
    assert!(super::credit::holds_what_it_owes(&chain, token));
    Ok(())
}

/// WHAT WHOEVER SWEEPS A CANCELLED TOKEN IS PAID (gofractally/psibase#2404,
/// "Cancelling an issuance"): the storage a sweep frees is refunded to
/// the account its transaction is billed to, whoever first paid for the
/// rows, by billing's ordinary rule for freed space. Held here for a
/// STRANGER to the token, after the deadline: it sweeps eight funded rows
/// of somebody else's cancelled token and its fuel GROWS; the same
/// transaction naming rows that are not there (nothing freed) costs it
/// fuel. The numbers are printed: what the node counts as freed, and
/// what the sweeper is credited.
// SWEEPING A CANCELLED TOKEN FREES ROWS THE SWEEPER DID NOT PAY FOR
// (gofractally/psibase#2445, VS-R36): the bytes go to the pool of freed
// bytes, to be redeemed by the accounts that have paid for disk; the
// sweeper is credited nothing and pays for its transaction. (Before, the
// sweeper was refunded the price of the freed bytes less a fee, and
// sweeping paid.)
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn whoever_sweeps_a_cancelled_token_is_not_credited_rows_it_did_not_pay_for(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let (alice, bob, sweeper) = (account!("alice"), account!("bob"), account!("sweeper"));
    chain.new_account(sweeper).unwrap();
    setup_enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 10_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, sweeper, 1_000_0000).get()?;
    // (The sweeper's first transaction takes its escrow, and its credit row
    // is written, on the system account: done here, so that the bytes
    // counted below are the sweeps' own. gofractally/psibase#2408.)
    Wrapper::push_from(&chain, sweeper).refresh_res().get()?;
    chain.finish_block();
    // Alice's own token, made and paid for with billing on: sixteen
    // funded escrows she holds for bob; then she cancels it, with no days
    // of her own: anybody may sweep at once.
    let a = Tokens::push_from(&chain, alice);
    let doomed = a
        .create(
            psibase::services::token_types::Precision::new(0).unwrap(),
            1_000_000u64.into(),
        )
        .get()?;
    a.mint(doomed, 1_000u64.into(), "".into()).get()?;
    let row = |kind: u8| Address::held(alice, bob, kind);
    for kind in 16..32u8 {
        a.transfer(
            doomed,
            Address::own(alice),
            row(kind),
            10u64.into(),
            "".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        )
        .get()?;
    }
    chain.finish_block();
    a.cancel(doomed, 0).get()?;
    chain.finish_block();

    let fees = |chain: &psibase::Chain| -> u64 {
        use crate::tables::tables::FeesOwedTable;
        (&chain.open::<_, FeesOwedTable>().get_index_pk())
            .into_iter()
            .map(|row| row.amount)
            .sum()
    };
    // (What a sweep frees is read from the token service's rows: those
    // that are there before it and gone after, each as the node counts
    // it. The capacity curve over the sweep and the block's end also has
    // what the system stored and freed for the transaction and the
    // block, which is not the same from one block to the next:
    // gofractally/psibase#2509.)
    let tokens_rows = || super::helpers::rows_under(&chain, &psio::to_key(&Tokens::SERVICE));
    // (THE TOKEN SERVICE LOGS EACH SWEPT ROW THAT HELD FUNDS: an entry of
    // its history log, in its tables 100 to 104, which the sweeper's
    // transaction writes and so pays for.)
    let log_rows = || -> Vec<(Vec<u8>, usize)> {
        (100u16..=104)
            .flat_map(|table| {
                super::helpers::rows_under(&chain, &psio::to_key(&(Tokens::SERVICE, table)))
            })
            .collect()
    };
    let logged = std::cell::Cell::new(0i64);
    let sweep = |rows: Vec<Address>| {
        let (fuel, before, owed) = (fuel_of(&chain, sweeper).value, tokens_rows(), fees(&chain));
        let log_before = super::helpers::rows_bytes(&log_rows());
        let swept = Tokens::push_from(&chain, sweeper).sweep(doomed, rows, vec![], vec![], false);
        let user = swept.trace.storage_settled().expect("settled").user;
        swept.get().unwrap();
        let owed = fees(&chain) - owed;
        let after = tokens_rows();
        logged.set(logged.get() + super::helpers::rows_bytes(&log_rows()) - log_before);
        let gone: Vec<_> = before
            .iter()
            .filter(|row| !after.iter().any(|kept| kept.0 == row.0))
            .cloned()
            .collect();
        // What the node counted for the sweeper's transaction is those rows.
        assert_eq!(
            user.objectiveRemoved as i64 - user.objectiveAdded as i64,
            super::helpers::rows_bytes(&before) - super::helpers::rows_bytes(&after)
        );
        chain.finish_block();
        (
            fuel_of(&chain, sweeper).value as i64 - fuel as i64,
            gone,
            owed as i64,
        )
    };
    // Nothing there to free (the kinds 48 up were never opened): the
    // transaction's own cost.
    let (cost, gone_nothing, fee_nothing) = sweep((48..56u8).map(row).collect());
    // Eight rows, twice.
    let (first, gone_first, fee_first) = sweep((16..24u8).map(row).collect());
    let (second, gone_second, fee_second) = sweep((24..32u8).map(row).collect());
    let (freed_nothing, freed_first, freed_second) = (
        super::helpers::rows_bytes(&gone_nothing),
        super::helpers::rows_bytes(&gone_first),
        super::helpers::rows_bytes(&gone_second),
    );
    println!(
        "sweeper: a sweep that frees nothing changes its fuel by {cost} (disk freed {freed_nothing}, fees {fee_nothing}); \
         eight rows: {first} (freed {freed_first} bytes, fees {fee_first}); eight more: {second} (freed {freed_second} bytes, fees {fee_second})"
    );
    assert!(
        cost < 0,
        "a transaction that frees nothing costs its sender: {cost}"
    );
    // Eight rows each time, all of one size: each is billed what the
    // node counts a row of its key and value as (they were 256 each, the
    // least cost of a row, before gofractally/psibase#2509).
    let sizes = |gone: &[(Vec<u8>, usize)]| {
        gone.iter()
            .map(|(key, value)| key.len() + value)
            .collect::<Vec<_>>()
    };
    println!(
        "sweeper: rows freed, key and value: {:?} and {:?}",
        sizes(&gone_first),
        sizes(&gone_second)
    );
    assert_eq!(
        (gone_nothing.len(), gone_first.len(), gone_second.len()),
        (0, 8, 8)
    );
    let each = sizes(&gone_first)[0];
    // (An address row of the token service: a key of 40 bytes and a
    // value of 40, billed 80 + 12 + 25.)
    assert_eq!((each, psibase::storage_cost(each as u64, 0)), (80, 117));
    assert!(
        sizes(&gone_first)
            .iter()
            .chain(&sizes(&gone_second))
            .all(|size| *size == each),
        "rows of one size"
    );
    let eight = 8 * psibase::storage_cost(each as u64, 0) as i64;
    assert_eq!(
        (freed_nothing, freed_first, freed_second),
        (0, eight, eight),
        "eight rows of {each} bytes"
    );
    // The sweeper's fuel fell by its transaction's cost, as when it freed
    // nothing (to the few units by which a transaction's size differs).
    assert!(
        first < 0 && second < 0,
        "the sweeper was credited tokens: {first}, {second}"
    );
    // And it holds no reserved disk for it: what it paid for is the log
    // entries of the sixteen funded rows it swept, to the byte (each the
    // same: a log row and an index row of each kind for the row's two
    // accounts), and nothing for the rows it freed.
    use crate::tables::tables::DiskAccountTable;
    let held = chain
        .open::<_, DiskAccountTable>()
        .get_index_pk()
        .get(&sweeper)
        .unwrap_or_default();
    println!(
        "sweeper: the log entries of the swept rows are {} billed bytes; it holds {held:?}",
        logged.get()
    );
    let entry = (psibase::storage_cost(19, 46)
        + 2 * psibase::storage_cost(27, 0)
        + 2 * psibase::storage_cost(31, 0)) as i64;
    assert_eq!(logged.get(), 16 * entry, "sixteen entries of {entry}");
    assert_eq!((held.reserved, held.cost_basis), (0, 0));
    // Nothing went to the fee receiver for the bytes: they are in the
    // pool, for the accounts that have paid for disk.
    assert!(
        (fee_first - fee_nothing).abs() < 100 && (fee_second - fee_nothing).abs() < 100,
        "{fee_nothing}, {fee_first}, {fee_second}"
    );
    let pool = super::disk::pool(&chain);
    println!("sweeper: the pool holds {} bytes", pool.bytes);
    // EVERY BYTE THE SWEEPS FREED IS ACCOUNTED FOR ONCE: netted against
    // what the same transaction wrote (the log entries of the rows it
    // swept), or in the pool. So what the sweeper holds as paid is its
    // log entries less what was netted, and the pool has the rest of the
    // sixteen rows; and it is never in credit for rows it did not pay for.
    let netted = 2 * eight - pool.bytes as i64;
    println!(
        "sweeper: of {} bytes freed, {netted} were netted against the {} it wrote; it holds {} as paid",
        2 * eight,
        logged.get(),
        held.paid
    );
    assert!(netted > 0 && netted < 2 * eight, "{netted}");
    assert_eq!(held.paid as i64, logged.get() - netted);
    Ok(())
}
