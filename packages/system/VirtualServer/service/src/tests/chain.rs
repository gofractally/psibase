use p256::ecdsa::{Signature, SigningKey, signature::hazmat::PrehashSigner};
use p256::pkcs8::DecodePrivateKey;
use psibase::{
    account,
    services::{
        auth_sig::SubjectPublicKeyInfo,
        credentials,
        invite::{self, InvPayload},
        tokens::{Decimal, Quantity},
        tokens2::{Address, KIND_FIRST_FREE},
        virtual_server::{fees_address, fuel_address},
    },
    *,
};
use rand::Rng;
use std::str::FromStr;

use crate::Wrapper;
use crate::tables::capacity_limit_pricing::Curve;

use super::utils::{fmt_mb, fmt_num, fmt_sys};

use super::helpers::{
    FEES, Tokens2, assert_error, buy_fuel, check_balance, escrow_balance, fees_held, own_balance,
    enable_billing as setup_enable_billing, initial_setup, send, system_writes,
};
use super::query::{
    DiskPricingState, get_billing_config, get_disk_state, get_invite_cost, get_network_vars,
    get_server_specs, get_total_consumed_disk, get_user_resources,
};

fn consumption_details(
    label: &str,
    chain: &psibase::Chain,
    account: AccountNumber,
    auth_token: &str,
) -> DiskPricingState {
    let consumed = get_total_consumed_disk(chain, account, auth_token);
    let disk = get_disk_state(chain);
    let (left, shortfall, excess) = (
        disk.remaining_capacity,
        disk.relay_shortfall.quantity.value,
        disk.relay_excess.quantity.value,
    );
    println!("--- {} ---", label);
    println!("  consumed:      {} bytes", fmt_num(consumed as u64));
    println!("  remaining_cap: {} MB", fmt_mb(left));
    println!("  shortfall:     {}", fmt_sys(shortfall));
    println!("  excess:        {}", fmt_sys(excess));
    disk
}

// shortfall tracking after consumption, capacity increases, and supply reductions
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn relay_balance_basics(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.finish_block();

    let token_prod = chain.login(PRODUCER_ACCOUNT, Wrapper::SERVICE)?;

    let initial_disk_state = get_disk_state(&chain);
    let initial_shortfall = initial_disk_state.relay_shortfall.quantity.value;
    assert!(initial_shortfall > 0, "Expected nonzero initial shortfall");

    // Increase server storage to accommodate increased obj allocation
    let mut specs = get_server_specs(&chain);
    specs.storage_bytes *= 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_specs(specs)
        .get()?;
    let after_propose = consumption_details("After propose", &chain, PRODUCER_ACCOUNT, &token_prod);

    // Finish the block, which triggers startBlock on the next block
    chain.finish_block();

    // startBlock frees some space when tx expires and it's removed from IncludedTrxTable,
    // so if anything we should expect a small increase in capacity after startBlock and
    // a corresponding shortfall decrease.
    let new_disk_state =
        consumption_details("After finish_block", &chain, PRODUCER_ACCOUNT, &token_prod);
    assert!(
        after_propose.remaining_capacity <= new_disk_state.remaining_capacity,
        "Unexpected consumption"
    );
    assert!(
        after_propose.relay_shortfall.quantity.value
            >= new_disk_state.relay_shortfall.quantity.value,
        "Unexpected consumption"
    );

    // Verify shortfall increased by exactly the cost of the consumed bytes
    // Consumption comes from: IncludedTrxTable
    let cap_consumed = initial_disk_state.remaining_capacity - new_disk_state.remaining_capacity;
    let cost = Curve::new(
        initial_disk_state.max_reserve.quantity.value,
        initial_disk_state.max_capacity,
        initial_disk_state.curve_d,
    )
    .pos_from_remaining_capacity(initial_disk_state.remaining_capacity)
    .cost_of(cap_consumed);
    let new_shortfall = new_disk_state.relay_shortfall.quantity.value;
    assert_eq!(new_shortfall, initial_shortfall + cost, "invalid increase");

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

    let shortfall_after_alloc = after_alloc.relay_shortfall.quantity.value;
    assert!(
        shortfall_after_alloc < new_shortfall,
        "Shortfall should decrease after disk increase ({} >= {})",
        fmt_num(shortfall_after_alloc),
        fmt_num(new_shortfall),
    );

    // Reduce system token supply → shortfall should decrease further
    let decrease = initial_disk_state.max_reserve.quantity.value / 2;
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .reduce_disk_budget(Quantity::from(decrease))
        .get()?;

    let after_supply_decrease = consumption_details(
        "After reducing system token supply",
        &chain,
        PRODUCER_ACCOUNT,
        &token_prod,
    );
    let shortfall_after_supply_decrease = after_supply_decrease.relay_shortfall.quantity.value;
    assert!(
        shortfall_after_supply_decrease < shortfall_after_alloc,
        "Shortfall should decrease after supply reduction ({} >= {})",
        fmt_num(shortfall_after_supply_decrease),
        fmt_num(shortfall_after_alloc),
    );

    chain.finish_block();
    assert!(
        check_disk_invariant("end of relay_balance_basics", &chain),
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
    // service is not called, and reads the escrow when asked.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, min_resource_buffer / 2).get()?;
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
        Tokens2::push_from(&chain, PRODUCER_ACCOUNT).transfer(
            token,
            fuel_address(PRODUCER_ACCOUNT, None),
            Address::own(PRODUCER_ACCOUNT),
            1u64.into(),
            "".into(),
            vec![],
            false,
        ),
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
    println!("{}", chain.trace_disk_usage(&result.trace, true));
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
fn system_writes_accumulate_shortfall(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    setup_enable_billing(&chain, token)?;

    let disk_before = get_disk_state(&chain);
    let net_before = disk_before.relay_shortfall.quantity.value as i128
        - disk_before.relay_excess.quantity.value as i128;

    // finish_block triggers system writes (startBlock) with empty user.
    // Even while billing is enabled, these should accumulate to the virtual balance
    // rather than billing a real account.
    chain.finish_block();

    let disk_after = get_disk_state(&chain);
    let net_after = disk_after.relay_shortfall.quantity.value as i128
        - disk_after.relay_excess.quantity.value as i128;

    assert!(
        net_after < net_before,
        "Expected the relay net to indicate data was freed by system writes \
         (net before={}, after={})",
        net_before,
        net_after,
    );

    // Confirm the free was exactly 92 bytes (the IncludedTrxTable row size:
    // its key and the PSSZ of the row, a one-byte header and 40 bytes)
    let freed_bytes =
        disk_after.remaining_capacity as i128 - disk_before.remaining_capacity as i128;
    assert_eq!(
        freed_bytes, 92,
        "Expected exactly 92 bytes freed by startBlock system writes, got {}",
        freed_bytes,
    );

    chain.finish_block();
    assert!(
        check_disk_invariant("end of system_writes_accumulate_shortfall", &chain),
        "disk accounting invariant violated"
    );

    Ok(())
}

// What settlement writes on the system account, measured: these are the bounds
// given to `Transact::systemWrite`.
//
// Fees are paid into an escrow the resource service holds for the receiver.
// The first settlement opens it, and the relay's; both are kept when empty,
// so no settlement after that allocates anything. The receiver withdraws to
// its own balance when it likes.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn settlement_pays_fees_into_the_receivers_escrow(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use crate::billing::FEES_OPEN_INLINE_BYTES;
    use crate::tables::capacity_limit_pricing::RELAY_OPEN_INLINE_BYTES;

    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    let bob = account!("bob");
    assert_eq!(fees_held(&chain, token, FEES), 0);

    // The transaction that enables billing is the first to be settled: the
    // relay's escrow opens, in the resource service's record, and the fee
    // escrow, in the receiver's (which exists: it has accepted the token).
    let enabling = setup_enable_billing(&chain, token)?;
    assert_eq!(
        enabling,
        vec![RELAY_OPEN_INLINE_BYTES as i64, FEES_OPEN_INLINE_BYTES as i64]
    );
    let fees = fees_held(&chain, token, FEES);
    assert!(fees > 0);
    assert_eq!(own_balance(&chain, token, FEES), 0);

    // After that settlement allocates nothing at all: not when it only pays
    // fees, and not when it moves funds into the relay again.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, FEES, 1_000_0000).get()?;
    let transfer = send(&chain, token, alice, bob, 1);
    transfer.get()?;
    assert_eq!(system_writes(&transfer.trace), Vec::<i64>::new());
    let writes_disk = Wrapper::push_from(&chain, alice).conf_buffer(Some(
        crate::tables::tables::BufferConfig {
            threshold_percent: 0,
            capacity: 0,
        },
    ));
    writes_disk.get()?;
    assert_eq!(system_writes(&writes_disk.trace), Vec::<i64>::new());
    let collected = fees_held(&chain, token, FEES);
    assert!(collected > fees);

    // The receiver takes part of what was collected, then the rest (its own
    // transaction's fees arrive in the escrow as it is settled). Nobody else can.
    let withdraw = |who: AccountNumber, amount: u64| {
        Tokens2::push_from(&chain, who).transfer(
            token,
            fees_address(FEES),
            Address::own(who),
            amount.into(),
            "".into(),
            vec![],
            false,
        )
    };
    assert_error(withdraw(alice, 1), "");
    let part = withdraw(FEES, 1);
    part.get()?;
    assert_eq!(system_writes(&part.trace), Vec::<i64>::new());
    assert_eq!(own_balance(&chain, token, FEES), 1);
    withdraw(FEES, collected - 1).get()?;
    assert_eq!(own_balance(&chain, token, FEES), collected);

    // An emptied escrow is kept, so the next payment into it allocates nothing.
    let after = send(&chain, token, alice, bob, 1);
    after.get()?;
    assert_eq!(system_writes(&after.trace), Vec::<i64>::new());

    chain.finish_block();
    assert!(check_disk_invariant("fees into the receiver's escrow", &chain));
    Ok(())
}

// Nothing is asked of the fee receiver. One that has never had anything of
// the token has no balance record: the first payment creates it, which is one
// of the cases the fee allowance covers. One that rejects the token is paid
// all the same: what its trustee puts in an escrow lands whatever its state.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn settlement_pays_a_receiver_that_rejects_the_token(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use crate::billing::FEES_OPEN_NEW_RECORD_BYTES;
    use crate::tables::capacity_limit_pricing::RELAY_OPEN_INLINE_BYTES;

    let alice = account!("alice");
    let bob = account!("bob");

    // A receiver with no record of the token.
    let token = initial_setup(&chain)?;
    let stranger = account!("stranger");
    chain.new_account(stranger)?;
    let enabling = super::helpers::enable_billing_with_receiver(&chain, token, stranger)?;
    println!("system writes, receiver with no record: {enabling:?}");
    assert_eq!(
        enabling,
        vec![
            RELAY_OPEN_INLINE_BYTES as i64,
            FEES_OPEN_NEW_RECORD_BYTES as i64
        ]
    );
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    let next = send(&chain, token, alice, bob, 1);
    next.get()?;
    assert_eq!(system_writes(&next.trace), Vec::<i64>::new());
    let fees = fees_held(&chain, token, stranger);
    assert!(fees > 0);

    // It turns the token away: transfers to its balance now fail, and
    // settlement goes on paying its escrow.
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, stranger, 1_000_0000).get()?;
    Tokens2::push_from(&chain, stranger)
        .setState(token, psibase::services::tokens2::STATE_REJECT)
        .get()?;
    assert_error(send(&chain, token, alice, stranger, 1), "");
    send(&chain, token, alice, bob, 1).get()?;
    assert!(fees_held(&chain, token, stranger) > fees);

    chain.finish_block();
    assert!(check_disk_invariant("receiver that rejects the token", &chain));
    Ok(())
}

// An escrow its beneficiary may withdraw from is listed in the beneficiary's
// balance record while that record has room. Anybody can open escrows in
// another account's name, so a record can be full when the relay's escrow (in
// the resource service's record) or the fee escrow (in the receiver's) is
// first paid into: it then has a row of its own, which is the most its
// opening can allocate.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn settlement_opens_escrows_in_full_records(chain: psibase::Chain) -> Result<(), psibase::Error> {
    use crate::billing::{FEES_OPEN_ROW_BYTES, FEE_RECEIVER_CREDIT_MAX_BYTES};
    use crate::tables::capacity_limit_pricing::RELAY_OPEN_MAX_BYTES;

    let token = initial_setup(&chain)?;
    let bob = account!("bob");

    Wrapper::push(&chain).init().get()?;
    chain.finish_block();
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(FEES, token)
        .get()?;
    // Bob holds sixteen escrows for the resource service and sixteen for the
    // fee receiver: their records are full.
    for beneficiary in [Wrapper::SERVICE, FEES] {
        for kind in 0..16u8 {
            Tokens2::push_from(&chain, bob)
                .transfer(
                    token,
                    Address::own(bob),
                    Address::held(bob, beneficiary, KIND_FIRST_FREE + kind),
                    1u64.into(),
                    "".into(),
                    vec![],
                    false,
                )
                .get()?;
        }
    }
    send(&chain, token, bob, PRODUCER_ACCOUNT, 50_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, 10_000_0000).get()?;
    let enabling = chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing();
    enabling.get()?;
    let opened = system_writes(&enabling.trace);
    println!("system writes, escrows opened as rows: {opened:?}");
    assert_eq!(
        opened,
        vec![RELAY_OPEN_MAX_BYTES as i64, FEES_OPEN_ROW_BYTES as i64]
    );
    assert_eq!(FEES_OPEN_ROW_BYTES, FEE_RECEIVER_CREDIT_MAX_BYTES);

    // And never again.
    let next = Wrapper::push_from(&chain, PRODUCER_ACCOUNT).conf_buffer(Some(
        crate::tables::tables::BufferConfig {
            threshold_percent: 0,
            capacity: 0,
        },
    ));
    next.get()?;
    assert_eq!(system_writes(&next.trace), Vec::<i64>::new());

    chain.finish_block();
    assert!(check_disk_invariant("escrows in full records", &chain));
    Ok(())
}

// A named reserve is not kept when it is empty. A transaction billed to one
// that costs exactly what it holds takes its last unit at settlement, when
// user billing is over: the row is freed on the system account.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn settlement_empties_a_named_reserve(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    setup_enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;

    let games = fuel_address(alice, Some("games"));
    let top_up = |amount: u64| {
        Tokens2::push_from(&chain, PRODUCER_ACCOUNT)
            .transfer(
                token,
                Address::own(PRODUCER_ACCOUNT),
                games.clone(),
                amount.into(),
                "".into(),
                vec![],
                false,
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
    let mut guess = quote(92)?;
    let mut emptied = None;
    for _ in 0..30 {
        Wrapper::push_from(&chain, alice)
            .del_res_sub("games".to_string())
            .get()?;
        top_up(guess)?;
        let billed = Wrapper::push_from(&chain, alice).bill_to_sub("games".to_string());
        if billed.trace.error.is_some() {
            assert_error(billed, "alice.games has insufficient resource balance");
            guess += (guess / 50).max(1);
            continue;
        }
        let left = escrow_balance(&chain, token, games.clone());
        if left == 0 {
            emptied = Some(system_writes(&billed.trace));
            break;
        }
        guess -= left;
    }
    let freed = emptied.expect("no transaction took exactly what the reserve held");
    println!("system writes, reserve emptied: {freed:?}");
    assert_eq!(freed.len(), 1);
    assert!(freed[0] < 0, "the reserve's row was not freed: {freed:?}");

    // The next deposit opens it again, paid for by whoever makes it.
    top_up(7)?;
    assert_eq!(escrow_balance(&chain, token, games), 7);

    chain.finish_block();
    assert!(check_disk_invariant("emptied reserve", &chain));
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
    // exactly. A fuel escrow is kept when it is empty, so settlement frees
    // nothing, and the next purchase finds it.
    for _ in 0..2 {
        let cost = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
            .get_cpu_cost(1)
            .get()?;
        assert!(cost.value > 0);
        buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, cost.value).get()?;

        let charged = chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, services::transact::Wrapper::SERVICE)
            .useCpuSys(alice, 1);
        charged.get()?;
        assert_eq!(
            Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
                .get_resources(alice)
                .get()?
                .value,
            0
        );
    }

    // One unit more than she has is refused.
    assert_error(
        chain
            .propose::<Wrapper>(PRODUCER_ACCOUNT, services::transact::Wrapper::SERVICE)
            .useCpuSys(alice, 1),
        "alice has insufficient resource balance",
    );

    chain.finish_block();
    assert!(check_disk_invariant("exhausted resource buffer settlement", &chain));
    Ok(())
}

// End to end: alice starts with only what her transaction's bytes cost and a
// little CPU, buys fuel in her first action (a plain transfer into her fuel
// escrow, of which the resource service is told nothing) and then does work
// the purchase pays for. The transaction is settled against what the escrow
// holds at its end.
//
// The CPU limit is the one thing set ahead of the work, from what the fuel
// held when the transaction started; `refresh_res` after the transfer raises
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
            actions.push(Tokens2::pack_from(alice).transfer(
                token,
                Address::own(alice),
                fuel_address(alice, None),
                purchase,
                memo.clone(),
                vec![],
                false,
            ));
            actions.push(Wrapper::pack_from(alice).refresh_res());
        }
        for _ in 0..TRANSFERS {
            actions.push(Tokens2::pack_from(alice).transfer(
                token,
                Address::own(alice),
                Address::own(bob),
                Quantity::from(1u64),
                memo.clone(),
                vec![],
                false,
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
    let left = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_resources(alice)
        .get()?
        .value;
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
    assert_eq!(games.tag.len(), 32);
    assert_ne!(games.tag, fuel_address(alice, Some("other")).tag);
    // Anybody pays into it.
    Tokens2::push_from(&chain, PRODUCER_ACCOUNT)
        .transfer(
            token,
            Address::own(PRODUCER_ACCOUNT),
            games.clone(),
            500_0000u64.into(),
            "".into(),
            vec![],
            false,
        )
        .get()?;
    let before = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_resources(alice)
        .get()?
        .value;

    // Its owner returns it to the main fuel: all of it arrives (alice pays for
    // the transaction from the same fuel).
    Wrapper::push_from(&chain, alice)
        .del_res_sub("games".to_string())
        .get()?;
    let after = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_resources(alice)
        .get()?
        .value;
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

// Bytes consumed since init
fn disk_consumed(chain: &psibase::Chain) -> u64 {
    let disk = get_disk_state(chain);
    disk.max_capacity - disk.remaining_capacity
}

fn status_row_bytes(chain: &psibase::Chain) -> u64 {
    let key = psio::to_key(&status_key());
    chain
        .kv_get_bytes(DbId::Native, &key)
        .map(|value| key.len() as u64 + value.len() as u64)
        .unwrap_or(0)
}

fn check_disk_invariant(label: &str, chain: &psibase::Chain) -> bool {
    let native = chain.database_usage(DbId::Native);
    let service = chain.database_usage(DbId::Service);
    let status = status_row_bytes(chain);

    let scanned_bytes = native + service - status;

    let svc_consumed = disk_consumed(chain);

    let delta = scanned_bytes as i128 - svc_consumed as i128;
    if delta != 0 {
        println!(
            "[{label}] scanned={} (native={} + service={} - status={}) == consumed={}, delta={}",
            fmt_num(scanned_bytes),
            fmt_num(native),
            fmt_num(service),
            fmt_num(status),
            fmt_num(svc_consumed),
            delta,
        );
    }
    delta == 0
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
    let after_boot = check_disk_invariant("after boot", &chain);

    // Test a few actions that exercise edge-case paths in database writes, namely those
    // cases where a table is written to by both native and a service.

    // The status row is written by native internally during an isVerify service upload.
    // The service is never called, but its code is checked when it is stored: the
    // smallest thing that is admitted is a module that exports the two entry points
    // every service must have, `start: (i64) -> ()` and `called: (i64, i64) -> ()`,
    // here with empty bodies.
    chain.deploy_service_with_flags(
        account!("vrfy-svc"),
        b"\0asm\x01\0\0\0\
          \x01\x0a\x02\x60\x01\x7e\0\x60\x02\x7e\x7e\0\
          \x03\x03\x02\0\x01\
          \x07\x12\x02\x05start\0\0\x06called\0\x01\
          \x0a\x07\x02\x02\0\x0b\x02\0\x0b",
        psibase::CodeRow::IS_VERIFY,
    )?;
    chain.finish_block();
    let after_isverify = check_disk_invariant("after isVerify service", &chain);

    // The status row is also written by the producer service when the producer set is changed
    let producers = psibase::services::producers::SERVICE;
    chain.new_account(account!("prod2"))?;
    let auth_any = psibase::Claim::default();
    psibase::services::producers::Wrapper::push_from(&chain, producers)
        .setProducers(vec![
            psibase::Producer {
                name: PRODUCER_ACCOUNT,
                auth: auth_any.clone(),
            },
            psibase::Producer {
                name: account!("prod2"),
                auth: auth_any,
            },
        ])
        .get()?;
    chain.finish_block();
    let after_producers = check_disk_invariant("after producer change", &chain);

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
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, cred_sys, min_resource_buffer).get()?;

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
    Tokens2::push_from(&chain, PRODUCER_ACCOUNT)
        .transfer(
            token,
            Address::own(PRODUCER_ACCOUNT),
            Address::held(invite, PRODUCER_ACCOUNT, invite::KIND_DEPOSIT),
            min_cost,
            "".into(),
            vec![],
            false,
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
        claims: vec![Claim {
            service: psibase::verifier_for(&inv_pubkey_der).unwrap(),
            rawData: inv_pubkey_der.clone().into(),
        }],
    };
    chain.fill_tapos(&mut trx, 2);
    let tx_packed = psio::to_pssz(&trx);
    let signing_key =
        SigningKey::from_pkcs8_pem(&private_key).map_err(|e| psibase::Error::new(e))?;
    let signature: Signature = signing_key
        .sign_prehash(&psibase::sha256(&tx_packed))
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

    let cred_resources = psio::from_pssz::<Quantity>(
        &chain
            .run_action(
                RunMode::RPC,
                false,
                Wrapper::pack_from(cred_sys).get_resources(cred_sys),
            )
            .action_traces[0]
            .raw_retval,
    )?;
    assert_eq!(cred_resources.value, min_resource_buffer);

    // The new account has the fuel the invite held for it.
    let new_fuel = Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_resources(account!("alicealice"))
        .get()?;
    assert!(new_fuel.value > 0, "the invited account has no fuel");

    Ok(())
}
