//! THE GAS A TRANSACTION STATES FOR THE CHECKS OF ITS CLAIMS IS BILLED AS
//! PROCESSOR TIME (doc/consensus/claims-build.md, 4.7;
//! gofractally/psibase#3275).
//!
//! The gas `startTransaction` is told (`claimGas`) is billed at the end
//! (`endTransaction`) as time at the rate the CPU pricing row keeps
//! (picoseconds a unit: the library's default until `cpu_proof_rate` sets
//! another), added to the time the end is told (`cpuNs`) and priced with
//! it. The arithmetic is the library's
//! (`psibase::claim_gas::billed_time`), held by the library's own test
//! (`stated_proof_gas_is_billed_as_time_rounded_up_and_clamped`). These
//! tests hold what THIS SERVICE does with it: which rate it bills at, who
//! sets the rate, that the time is priced as the rest of the
//! transaction's time is, and that a time the service refuses for its
//! size fails the transaction.
//!
//! WHAT THEY SHOW AND WHAT THEY DO NOT. A transaction a tester really
//! runs is billed the time its run took, which is never the same twice,
//! and states no gas unless it carries a claim. So every test here sends
//! THE TWO CALLS OF THE BILLING INTERFACE BY HAND, AS `transact` ITSELF
//! (`billed_by_hand`: one transaction the producer stages, of the two
//! calls), with a time and a gas chosen to the unit, ON A CHAIN WHOSE
//! `transact` HAS BEEN TOLD THAT NOBODY BILLS (`transact_names_nobody`),
//! so that those two are the only calls the service gets. They do NOT
//! show that a real transaction with a claim is billed for its proofs on
//! a packaged chain. (What `Transact` hands is held elsewhere: the C++
//! build's own case is in
//! `packages/system/Transact/test/Transact-test.cpp`, and the Rust
//! build's in the node's crate,
//! `transact_hands_the_billing_service_the_gas_a_transaction_states` in
//! `rust/node/psinode-native/tests/system_services.rs`.)
//!
//! TWO MORE, of the arithmetic the billed time goes through, with no proof
//! gas in them: the time billed in a block is a sum that never wraps, and
//! a billable unit of 0 is refused where it is set.

use super::chain::fuel_of;
use super::helpers::{
    assert_error, billed_by_hand, buy_fuel, enable_billing, initial_setup, transact_names_nobody,
};
use crate::resource_type::ResourceType;
use crate::tables::tables::{BufferConfig, RateLimitPricing, RateLimitPricingTable};
use crate::Wrapper;
use psibase::claim_gas::{billed_time, DEFAULT_PICOSECONDS_A_UNIT};
use psibase::services::token_types::TID;
use psibase::{
    account, tester::PRODUCER_ACCOUNT, AccountNumber, Chain, ChainEmptyResult, Push, Table,
};

const ALICE: AccountNumber = account!("alice");

/// The gas the tests state: what a signer that counts its claims states
/// for one check (`claim_gas::SIGNATURE_CHECK`). At 80 picoseconds a unit
/// it stands for 4 ms, four of the CPU row's billable units.
const GAS: u64 = 50_000_000;

/// A pricing row for a rate-limited resource, as the chain holds it.
fn pricing(chain: &Chain, resource: ResourceType) -> RateLimitPricing {
    chain
        .open::<_, RateLimitPricingTable>()
        .get_index_pk()
        .get(&resource.as_id())
        .expect("a pricing row")
}

/// What the service says `ns` nanoseconds of CPU cost now.
fn cpu_cost(chain: &Chain, ns: u64) -> Result<u64, psibase::Error> {
    Ok(Wrapper::push_from(chain, PRODUCER_ACCOUNT)
        .get_cpu_cost(ns)
        .get()?
        .value)
}

/// A chain that bills, on which alice keeps no buffer: her fuel is what is
/// bought for her, to the unit, and a charge she cannot pay is refused.
/// `transact` is then told that nobody bills: from here on the service is
/// called by hand alone (`charge`).
fn chain_that_bills(chain: &Chain) -> Result<TID, psibase::Error> {
    let token = initial_setup(chain)?;
    Wrapper::push_from(chain, ALICE)
        .conf_buffer(Some(BufferConfig {
            threshold_percent: 0,
            capacity: 0,
        }))
        .get()?;
    enable_billing(chain, token)?;
    transact_names_nobody(chain);
    Ok(token)
}

/// `transact` tells the service of a transaction of alice's that states
/// `gas` for its proofs and ran `ns` nanoseconds: the two calls of the
/// billing interface, sent as `transact` in one transaction the producer
/// stages. Its size is told as 0 bytes, so nothing is charged for
/// bandwidth and the time is all there is to pay.
fn charge(chain: &Chain, ns: u64, gas: u64) -> ChainEmptyResult {
    billed_by_hand(chain, ALICE, 0, ns, gas)
}

/// The service itself sets the rate (a transaction the producer stages).
fn set_rate(chain: &Chain, ps_per_unit: u64) -> ChainEmptyResult {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .cpu_proof_rate(ps_per_unit)
}

// THE STATED GAS IS BILLED AT THE RATE THE CPU ROW KEEPS, ADDED TO THE
// TIME THE TRANSACTION RAN, AND PRICED WITH IT. `init` wrote the library's
// default rate. Alice holds exactly what the service itself quotes for the
// sum (`get_cpu_cost` of `billed_time`): the charge takes all of it. With
// what the run's own time costs she cannot pay for the same charge, and
// can pay for one that states nothing.
// FAULT THIS CATCHES: the stated gas dropped between the start and the
// end, or billed at no rate
// (alice would keep fuel after the first charge, and the second would not
// be refused); `init` leaving the rate at 0 or at a figure of its own; the
// proofs' time priced apart from the run's time, by another rule than the
// one `get_cpu_cost` quotes (her fuel would not come to exactly 0).
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn stated_proof_gas_is_billed_as_cpu_time_at_the_rate_kept(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = chain_that_bills(&chain)?;
    let cpu = pricing(&chain, ResourceType::Cpu);
    assert_eq!(cpu.proof_ps_per_unit, DEFAULT_PICOSECONDS_A_UNIT);
    assert!(cpu.proof_ps_per_unit > 0);
    // (only the CPU row has a use for a rate)
    assert_eq!(pricing(&chain, ResourceType::Net).proof_ps_per_unit, 0);

    // 1 ns of the run and what the stated gas stands for, as one time
    let ns = billed_time(1, GAS, cpu.proof_ps_per_unit);
    let with = cpu_cost(&chain, ns)?;
    assert!(
        with > cpu_cost(&chain, 1)?,
        "the stated gas shows in the price"
    );
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, ALICE, with).get()?;
    charge(&chain, 1, GAS).get()?;
    assert_eq!(fuel_of(&chain, ALICE).value, 0);

    // What the run's own nanosecond costs does not pay for the stated gas,
    let alone = cpu_cost(&chain, 1)?;
    assert!(cpu_cost(&chain, ns)? > alone);
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, ALICE, alone).get()?;
    assert_error(
        charge(&chain, 1, GAS),
        "alice has insufficient resource balance",
    );
    // and pays for a transaction that states nothing, as it did before.
    charge(&chain, 1, 0).get()?;
    assert_eq!(fuel_of(&chain, ALICE).value, 0);
    Ok(())
}

// THE RATE IS THE SERVICE'S OWN TO SET, AS ITS OTHER PRICES ARE; A CHANGED
// RATE CHANGES WHAT THE SAME STATED GAS COSTS; A RATE OF 0 IS ALLOWED AND
// BILLS NOTHING FOR PROOFS.
// FAULT THIS CATCHES: the rate set by whoever asks; `cpu_proof_rate` not
// storing the rate, or storing it in the network's row; the charge billed
// at the default whatever the row says; a rate of 0 refused, or a charge
// under it that still bills the stated gas.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_rate_of_proof_gas_is_the_services_to_set_and_0_bills_nothing(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let token = chain_that_bills(&chain)?;
    let default = pricing(&chain, ResourceType::Cpu).proof_ps_per_unit;
    assert!(default > 0);
    let tripled = default * 3;

    // Not the producer, who pays for the staged transaction that sets it.
    assert_error(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT).cpu_proof_rate(tripled),
        "Unauthorized",
    );
    assert_eq!(
        pricing(&chain, ResourceType::Cpu).proof_ps_per_unit,
        default
    );

    set_rate(&chain, tripled).get()?;
    assert_eq!(
        pricing(&chain, ResourceType::Cpu).proof_ps_per_unit,
        tripled
    );
    assert_eq!(pricing(&chain, ResourceType::Net).proof_ps_per_unit, 0);
    // The same gas costs more than it did, and alice is charged that.
    let at_default = cpu_cost(&chain, billed_time(1, GAS, default))?;
    let at_tripled = cpu_cost(&chain, billed_time(1, GAS, tripled))?;
    assert!(at_tripled > at_default, "{at_tripled} {at_default}");
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, ALICE, at_tripled).get()?;
    charge(&chain, 1, GAS).get()?;
    assert_eq!(fuel_of(&chain, ALICE).value, 0);

    // 0: the same charge costs what its nanosecond costs, and no more.
    set_rate(&chain, 0).get()?;
    assert_eq!(pricing(&chain, ResourceType::Cpu).proof_ps_per_unit, 0);
    let alone = cpu_cost(&chain, 1)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, ALICE, alone).get()?;
    charge(&chain, 1, GAS).get()?;
    assert_eq!(fuel_of(&chain, ALICE).value, 0);
    assert_error(
        charge(&chain, 1, GAS),
        "alice has insufficient resource balance",
    );
    Ok(())
}

// A TIME THAT DOES NOT FIT IS NOT BILLED AT A CAP: THE TRANSACTION FAILS.
// The service refuses a time that does not fit a signed 64-bit number of
// nanoseconds: the largest it takes is 2^63 - 1, some 292 years. The
// library's `billed_time` holds a sum that passes 64 bits at 2^64 - 1;
// the service bills neither that nor anything else above 2^63 - 1:
// `endTransaction` fails with `Consumed CPU overflow`, and the transaction
// with it (doc/consensus/claims-build.md, 4.7).
// THE REACH IS A CHAIN'S OWN SETTINGS. At the default rate no stated gas
// comes near it, whatever the chain's limit, and the whole default limit
// is 343,597,384 ns. A chain whose limit is 2^64 - 1 reaches it at a rate
// of 500 picoseconds a unit and not at 499: the two charges here. At 499
// the time fits, so the charge reaches the payer, who holds nothing; at
// 500 it is one nanosecond over, and nobody is charged.
// FAULT THIS CATCHES: a sum over the largest billed at a cap, or wrapped
// (the charge at 500 would reach alice as the one at 499 does, and be
// refused for her fuel, not for its size); the largest moved without the
// text saying so.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_time_over_the_largest_the_service_bills_fails_the_transaction(
    chain: Chain,
) -> Result<(), psibase::Error> {
    chain_that_bills(&chain)?;
    const LARGEST: u64 = i64::MAX as u64;
    assert_eq!(
        billed_time(
            0,
            psibase::claim_gas::DEFAULT_PAIR.limit,
            DEFAULT_PICOSECONDS_A_UNIT
        ),
        343_597_384
    );
    assert!(billed_time(0, u64::MAX, DEFAULT_PICOSECONDS_A_UNIT) < LARGEST);

    assert!(billed_time(0, u64::MAX, 499) < LARGEST);
    set_rate(&chain, 499).get()?;
    assert_error(
        charge(&chain, 0, u64::MAX),
        "alice has insufficient resource balance",
    );

    assert_eq!(billed_time(0, u64::MAX, 500), LARGEST + 1);
    set_rate(&chain, 500).get()?;
    assert_error(charge(&chain, 0, u64::MAX), "Consumed CPU overflow");
    Ok(())
}

// THE TIME BILLED IN A BLOCK IS A SUM THAT NEVER WRAPS: the charge that
// would take it past 2^64 - 1 ns fails, with `CPU usage of the block
// overflow`, and leaves the sum as it was.
// The chain here counts and does not bill (`init` alone): the time the
// service is told is added to its block's sum and nobody is charged
// for it, so no charge is held to anybody's fuel. All the test's charges
// are in ONE block. Two fill the sum past three quarters of 64 bits (the
// largest time one transaction is billed, 2^63 - 1 ns, and 2^62 ns); a
// third of 2^63 - 2 ns is over what is left (at most 2^62 ns), and is
// the one refused. A charge that fits is taken after it.
// NO TWO CHARGES HERE ARE THE SAME CALL. In one block the same call is
// the same transaction (the same expiration, reference block and
// action), and `transact` refuses a transaction it has applied, with
// `duplicate transaction`, before anything of it runs. A third charge of
// the first one's amount would be refused for that and never reach the
// sum: so this test was first written, and so it could not have turned
// green.
// WHAT THIS DOES NOT SHOW: that a later block begins a new sum
// (`roll::Rate::step`; read, not run here).
// FAULT THIS CATCHES: the sum added with a plain `+=`, which the
// packages' release build does not check: the third charge would go
// through with no error.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_time_billed_in_a_block_never_wraps(mut chain: Chain) -> Result<(), psibase::Error> {
    initial_setup(&chain)?;
    Wrapper::push(&chain).init().get()?;
    // (the charges are the two calls sent by hand: see `charge`)
    transact_names_nobody(&chain);
    // Every charge below is in the block started here.
    chain.start_block();
    chain.set_auto_block_start(false);
    let used = |chain: &Chain| pricing(chain, ResourceType::Cpu).current_usage;
    const LARGEST: u64 = i64::MAX as u64;
    const QUARTER: u64 = 1 << 62;
    // More than the block's own transactions add: 2^40 ns, 18 minutes.
    const OWN: u64 = 1 << 40;
    assert!(used(&chain) < OWN);

    charge(&chain, LARGEST, 0).get()?;
    charge(&chain, QUARTER, 0).get()?;
    let before = used(&chain);
    assert!(
        before >= LARGEST + QUARTER && before - (LARGEST + QUARTER) < OWN,
        "{before}"
    );

    // (Not `LARGEST` again: see above.)
    const OVER: u64 = LARGEST - 1;
    assert!(before.checked_add(OVER).is_none());
    assert_error(charge(&chain, OVER, 0), "CPU usage of the block overflow");
    assert_eq!(used(&chain), before, "the refused charge left nothing");

    charge(&chain, 1, 0).get()?;
    let after = used(&chain);
    assert!(after > before && after - before < OWN, "{after} {before}");
    Ok(())
}

// A BILLABLE UNIT OF 0 IS REFUSED, for processor time and for bandwidth:
// `cpu_min_unit` and `net_min_unit` fail with `Billable unit must be
// greater than 0` and the row keeps its unit. The unit divides: what a
// transaction used is rounded up to whole units (`consume`,
// `get_cpu_cost`, `get_net_cost`), and a block's time is counted in them
// (`cpu_limit`). With a unit of 0 each of those divides by zero.
// WHAT A UNIT OF 0 DID BEFORE THE REFUSAL, on a chain that counts use (by
// reading; this test shows the first): for processor time the
// transaction that set it failed at its own end, by the division and in
// no words of the service; for bandwidth it was taken, bandwidth being
// counted before a transaction's actions run, and every transaction
// after it failed at its start, the one that could set the unit back
// among them.
// Both setters are the service's own to send (a transaction of its
// account; here one the producer stages), as its other prices are.
// FAULT THIS CATCHES: a setter that takes 0, or fails for it in other
// words than the refusal's; one of the two setters left without the
// refusal; a refusal that also refuses a unit that is not 0; a setter
// anybody may send. (A unit of CPU over a block's CPU capacity is
// refused too, in words of its own: `network_settings.rs`.)
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_billable_unit_of_0_is_refused(chain: Chain) -> Result<(), psibase::Error> {
    initial_setup(&chain)?;
    Wrapper::push(&chain).init().get()?;
    let unit = |chain: &Chain, resource| pricing(chain, resource).billable_unit;
    let own = || chain.propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE);
    let (cpu, net) = (
        unit(&chain, ResourceType::Cpu),
        unit(&chain, ResourceType::Net),
    );
    assert!(cpu > 0 && net > 0, "{cpu} {net}");

    assert_error(
        own().cpu_min_unit(0),
        "Billable unit must be greater than 0",
    );
    assert_error(
        own().net_min_unit(0),
        "Billable unit must be greater than 0",
    );
    assert_eq!(unit(&chain, ResourceType::Cpu), cpu);
    assert_eq!(unit(&chain, ResourceType::Net), net);

    // A unit that is not 0 is the service's to set, and nobody else's.
    // (For CPU up to a block's CPU capacity, which this one is far under.)
    own().cpu_min_unit(cpu + 1).get()?;
    own().net_min_unit(net + 1).get()?;
    assert_eq!(unit(&chain, ResourceType::Cpu), cpu + 1);
    assert_eq!(unit(&chain, ResourceType::Net), net + 1);
    assert_error(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT).cpu_min_unit(cpu),
        "Unauthorized",
    );
    assert_error(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT).net_min_unit(net),
        "Unauthorized",
    );
    assert_eq!(unit(&chain, ResourceType::Cpu), cpu + 1);
    assert_eq!(unit(&chain, ResourceType::Net), net + 1);
    Ok(())
}
