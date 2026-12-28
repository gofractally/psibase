//! WHAT `set_network_variables` REFUSES, AND WHAT THE DERIVATION OF A
//! BLOCK'S CAPACITIES REFUSES OF A STORED ROW.
//!
//! WHAT THIS FILE SHOWS. Refused in words, and the chain makes a block and
//! takes a transaction after each: a share of the second for the system
//! that is above the second, or leaves a block no CPU, or leaves it less
//! than the least CPU capacity; a replay factor of 0, or one that leaves
//! less than the least; two storage allotments whose sum passes 64 bits.
//! The share and the allotments also by a stored row no setter wrote,
//! where the capacities are derived. And on a chain that bills: at the
//! least CPU capacity transactions run, the one that sets the variables
//! among them; and a CPU billable unit over a block's CPU capacity is
//! refused, in one set of words, by the unit's setter, by the setter of
//! the variables and where the capacity is derived, a billed transaction
//! after each refusal running with the time limit it had before.
//!
//! WHAT IT DOES NOT SHOW: that no setting of the network's variables
//! stops a chain. One is known and not mended: a stored replay factor of
//! 0 that no setter wrote. It fails the transaction that derives the
//! capacities, by a division by zero and in no words of the service; by
//! reading, it does not stop a block. The service's other settings (its
//! prices, the disk's parameters) are not this file's.
//!
//! (A second was known: 0 for the most producers there may be, which the
//! bandwidth is divided by. It cannot be stored any more. The most
//! producers is written by the producers' own decision alone, `propose`
//! of `MaxProducers` (gofractally/psibase#2484), and the producers'
//! service refuses a maximum below the number of producers in force,
//! which is never none: "the maximum is below the number of producers in
//! force". With no decision it is that service's default, which is not
//! 0.)
//!
//! WHY. A block's capacities are derived from the variables
//! (`NetworkSpecs::update`), and the first call of the service in every
//! block divides the use of the block before by them (`roll::Rate::step`).
//! The packages' release build does not check arithmetic: a difference
//! below zero wraps to a huge capacity, and a capacity of 0 is a division
//! by zero in every billed transaction from then on, which none could mend.
//! And with billing on no transaction's time limit is more than the
//! block's CPU capacity: under a capacity less than a transaction takes,
//! none runs on a node that makes blocks.
//!
//! WHO SETS THEM: `set_network_variables` and `set_specs` are the service's
//! own to send (a transaction of its account; here one the producer
//! stages). Nobody else's is taken.
//!
//! A ROW NO SETTER WROTE: where a test holds what the service does with a
//! stored row a setter would have refused, it writes the row in the chain's
//! state directly, between two blocks (`write_raw`).

use super::disk::ALICE;
use super::helpers::{assert_error, billing_events, push_actions};
use super::query::{get_network_vars, get_server_specs};
use crate::tables::tables::{
    NetworkSpecs, NetworkSpecsTable, NetworkVariables, NetworkVariablesTable,
    RateLimitPricingTable, ServerSpecs,
};
use crate::Wrapper;
use psibase::{
    tester::PRODUCER_ACCOUNT, AccountNumber, Chain, ChainEmptyResult, DbId, Push, ServiceWrapper,
    Table,
};

/// A second, in nanoseconds: what a block's CPU capacity is taken out of.
const SECOND: u64 = 1_000_000_000;

/// THE LEAST CPU CAPACITY A BLOCK MAY HAVE, in nanoseconds, written out
/// here and not read from the service: a figure changed there fails here.
const LEAST: u64 = 50_000_000;

/// What a capacity under the least is refused as, where the variables are
/// set and where the capacity is derived.
const UNDER_LEAST: &str = "Block CPU capacity must be at least 50000000 ns";

/// What a share of the second that leaves a block nothing is refused as.
const NONE_LEFT: &str = "per_block_sys_cpu_ns leaves the network no CPU time";

/// What a CPU billable unit over a block's CPU capacity is refused as,
/// wherever either figure is set and where the capacity is derived.
const UNIT_OVER: &str = "CPU billable unit must not be more than the block CPU capacity";

/// The service itself sets the variables (a transaction the producer
/// stages).
fn set_variables(chain: &Chain, variables: &NetworkVariables) -> ChainEmptyResult {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_network_variables(variables.clone())
}

/// The service itself sets the server's specs: the other road to where the
/// capacities are derived.
fn set_specs(chain: &Chain, specs: &ServerSpecs) -> ChainEmptyResult {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .set_specs(specs.clone())
}

/// The capacities as the chain holds them.
fn specs(chain: &Chain) -> NetworkSpecs {
    chain
        .open::<_, NetworkSpecsTable>()
        .get_index_pk()
        .get(&())
        .expect("the network's specs")
}

/// The four figures of the variables, to compare.
fn figures(variables: &NetworkVariables) -> (u8, u64, u64, u64) {
    (
        variables.block_replay_factor,
        variables.per_block_sys_cpu_ns,
        variables.obj_storage_bytes,
        variables.subj_storage_bytes,
    )
}

/// Writes the variables' row as no setter would: in the chain's state
/// directly, between two blocks, and kept (`Chain::commit_state`). The
/// test then reads the row back as the service does, so that a key that
/// is not the row's fails here and not later, as something else.
fn write_raw(chain: &mut Chain, variables: &NetworkVariables) {
    // The table's prefix, then the primary index; the row's own key is
    // empty.
    let mut key = psio::to_key(&(
        NetworkVariablesTable::SERVICE,
        NetworkVariablesTable::TABLE_INDEX,
    ));
    key.push(0);
    chain.finish_block();
    chain.kv_put_bytes(DbId::Service, &key, &psio::to_pssz(variables));
    chain.commit_state();
    chain.start_block();
    assert_eq!(
        figures(&get_network_vars(chain)),
        figures(variables),
        "the service reads the row the test wrote"
    );
}

/// The chain finishes its block, starts the next and takes a transaction
/// in it. (A block whose start fails stops the test where it is: the
/// tester's `startBlock failed`.)
fn goes_on(chain: &Chain) -> Result<(), psibase::Error> {
    chain.finish_block();
    chain.start_block();
    Wrapper::push(chain).is_billing_enabled().get()?;
    Ok(())
}

/// THE PROCESSOR TIME THE SERVICE WAS TOLD the last transaction billed to
/// `payer` took, in nanoseconds: the figure of the payer's billing event,
/// which is what `Transact` handed `useCpuSys`. Finishes the block.
fn told_ns(chain: &Chain, payer: AccountNumber) -> u64 {
    billing_events(chain)
        .ui
        .iter()
        .rev()
        .find(|(readers, _)| readers == &vec![payer])
        .expect("the payer is told")
        .1
        .cpu_ns
}

/// The service itself sets the CPU billable unit.
fn set_unit(chain: &Chain, ns: u64) -> ChainEmptyResult {
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .cpu_min_unit(ns)
}

/// The CPU billable unit as the chain holds it (the CPU row of the
/// pricing table is its row 0).
fn unit(chain: &Chain) -> u64 {
    chain
        .open::<_, RateLimitPricingTable>()
        .get_index_pk()
        .get(&0u8)
        .expect("the CPU pricing row")
        .billable_unit
}

/// THE TIME LIMIT THE SERVICE GAVE A TRANSACTION, in nanoseconds: what it
/// handed `cpu-limit` when the transaction's payer was named
/// (`setBillableAcc`), which is the first such call of a transaction.
/// Read from the transaction's trace, which the tester keeps; nothing in
/// the service depends on it.
fn limit_given(trace: &psibase::TransactionTrace) -> u64 {
    fn walk(atrace: &psibase::ActionTrace, found: &mut Vec<Option<u64>>) {
        let action = &atrace.action;
        if action.sender == Wrapper::SERVICE
            && action.service == psibase::services::cpu_limit::SERVICE
            && action.method == psibase::MethodNumber::from("setCpuLimit")
        {
            let args =
                psio::from_pssz::<psibase::services::cpu_limit::action_structs::setCpuLimit>(
                    &action.rawData,
                )
                .expect("the arguments of setCpuLimit");
            found.push(args.limit_ns);
        }
        for inner in &atrace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, found);
            }
        }
    }
    let mut found = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut found);
    }
    found
        .first()
        .copied()
        .expect("the service gave the transaction a limit")
        .expect("billing is on: the limit is a figure")
}

/// A billed transaction of another payer than the setter's: it runs, and
/// the time limit it was given is returned.
fn runs_with_limit(chain: &Chain, when: &str) -> u64 {
    let trace = push_actions(chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    assert!(
        trace.error.is_none(),
        "a billed transaction {when}: {:?}",
        trace.error_text()
    );
    limit_given(&trace)
}

// THE SYSTEM'S SHARE OF THE SECOND, AND THE REPLAY FACTOR, LEAVE A BLOCK AT
// LEAST THE LEAST CPU CAPACITY. A block's CPU capacity is what is left of
// the second after `per_block_sys_cpu_ns`, divided by the replay factor.
// The setter refuses, each in its own words:
// * a share that leaves less than 1 ns after the division, with
//   `per_block_sys_cpu_ns leaves the network no CPU time`: one above the
//   second and the largest 64-bit number (the difference would be below
//   zero), the second itself, a nanosecond under it, and the second less
//   one fewer than the factor (each leaves 0);
// * a share that leaves a capacity under the least, 50 ms, with `Block
//   CPU capacity must be at least 50000000 ns`: the second less the
//   factor, which leaves 1 ns, and one over the largest share taken,
//   which leaves the least less 1 ns;
// * a replay factor that does the same at the share the chain has: one
//   over the largest factor taken.
// After each refusal the variables and the capacity are what they were,
// and the chain makes a block and takes a transaction. The largest share
// taken is the second less the factor times the least: it and the one
// under it are taken and leave exactly the least; so does the largest
// factor at the share the chain starts with. At each the chain starts
// blocks and takes transactions.
// BILLING IS OFF HERE, so no transaction has a time limit: what the least
// capacity is FOR is in the three tests after this one.
// WHAT A REFUSED SHARE DID BEFORE ITS REFUSAL (by reading; the tests of
// this file showed the first two): above the second it was taken and the
// capacity wrapped, to some 3.7e18 ns for one above it; at the second, and
// under it by less than the factor, it was taken, the capacity was 0, and
// the start of the next block failed by a division by zero, as every
// start after it would; under the least it was taken, see the last test
// of this file.
// FAULT THIS CATCHES: a setter that takes such a share or factor; one
// that refuses it in other words, or only where the capacity is derived;
// a least capacity that is another figure than 50 ms, or held one
// nanosecond off; a setter anybody may send.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_systems_share_of_the_second_leaves_a_block_cpu_time(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    assert!(factor > 1, "{factor}");
    let before = specs(&chain).cpu_ns;
    assert_eq!(before, (SECOND - vars.per_block_sys_cpu_ns) / factor);
    assert!(before > LEAST, "{before}");
    let with = |share: u64| NetworkVariables {
        per_block_sys_cpu_ns: share,
        ..vars.clone()
    };
    let refused = |asked: &NetworkVariables, words: &str| -> Result<(), psibase::Error> {
        assert_error(set_variables(&chain, asked), words);
        assert_eq!(
            figures(&get_network_vars(&chain)),
            figures(&vars),
            "{:?}",
            figures(asked)
        );
        assert_eq!(specs(&chain).cpu_ns, before, "{:?}", figures(asked));
        goes_on(&chain)
    };

    // The largest share that leaves a block the least capacity.
    let largest = SECOND - LEAST * factor;
    assert_eq!((SECOND - largest) / factor, LEAST);
    assert_eq!((SECOND - (largest + 1)) / factor, LEAST - 1);
    for share in [
        SECOND + 1,
        u64::MAX,
        SECOND,
        SECOND - 1,
        SECOND - factor + 1,
    ] {
        refused(&with(share), NONE_LEFT)?;
    }
    for share in [SECOND - factor, largest + 1] {
        refused(&with(share), UNDER_LEAST)?;
    }

    // The same bound by the other figure: the largest replay factor at
    // the share the chain has.
    let most = (SECOND - vars.per_block_sys_cpu_ns) / LEAST;
    assert!(most > factor && most < u8::MAX as u64, "{most}");
    let with_factor = |factor: u64| NetworkVariables {
        block_replay_factor: factor as u8,
        ..vars.clone()
    };
    assert!((SECOND - vars.per_block_sys_cpu_ns) / (most + 1) < LEAST);
    refused(&with_factor(most + 1), UNDER_LEAST)?;

    // Not the producer, who pays for the staged transaction that sets it.
    assert_error(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT).set_network_variables(with(largest)),
        "Unauthorized",
    );
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));

    // One under the bound, and the bound: each is taken and leaves the
    // least capacity. Then the largest factor, at the share there was.
    for share in [largest - 1, largest] {
        set_variables(&chain, &with(share)).get()?;
        assert_eq!(get_network_vars(&chain).per_block_sys_cpu_ns, share);
        assert_eq!(specs(&chain).cpu_ns, LEAST);
        goes_on(&chain)?;
    }
    set_variables(&chain, &with_factor(most)).get()?;
    assert_eq!(
        figures(&get_network_vars(&chain)),
        figures(&with_factor(most))
    );
    let least = specs(&chain).cpu_ns;
    assert_eq!(least, (SECOND - vars.per_block_sys_cpu_ns) / most);
    assert!(least >= LEAST, "{least}");
    goes_on(&chain)?;
    Ok(())
}

// A STORED SHARE NO SETTER WROTE DOES NOT WRAP THE CAPACITY AND DOES NOT
// MAKE IT 0. The capacity is derived again whenever the server's specs
// are set, from the row as it is stored. With a share above the second in
// the row, `set_specs` fails with `CPU capacity underflow`; with a share
// that leaves nothing after the division, with `CPU capacity must be
// greater than 0`. Either way the capacity the chain holds is what it
// was, and the chain makes a block and takes a transaction.
// (The variables are first set to what they are, through the setter, so
// that the row the test then writes over is one the service counted.)
// WHAT THIS DOES NOT SHOW: a stored replay factor of 0, which fails the
// transaction that derives from it by a division by zero, in no words of
// the service (by reading).
// FAULT THIS CATCHES: the difference taken with a plain `-`, which the
// packages' release build does not check (`set_specs` would be taken and
// the capacity would be some 3.7e18 ns); a capacity of 0 stored where it
// is derived (`set_specs` would be taken, and the start of the next block
// would fail).
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_stored_share_no_setter_wrote_fails_where_the_capacity_is_derived(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    assert!(factor > 1, "{factor}");
    set_variables(&chain, &vars).get()?;
    let before = specs(&chain).cpu_ns;
    let server = get_server_specs(&chain);
    let with = |share: u64| NetworkVariables {
        per_block_sys_cpu_ns: share,
        ..vars.clone()
    };

    write_raw(&mut chain, &with(SECOND + 1));
    assert_error(set_specs(&chain, &server), "CPU capacity underflow");
    assert_eq!(specs(&chain).cpu_ns, before);
    goes_on(&chain)?;

    write_raw(&mut chain, &with(SECOND - 1));
    assert_error(
        set_specs(&chain, &server),
        "CPU capacity must be greater than 0",
    );
    assert_eq!(specs(&chain).cpu_ns, before);
    goes_on(&chain)?;

    // The row as a setter leaves it: the same specs are taken again.
    write_raw(&mut chain, &vars);
    set_specs(&chain, &server).get()?;
    assert_eq!(specs(&chain).cpu_ns, before);
    Ok(())
}

// THE STORAGE ALLOTTED IS A SUM THAT IS NEVER TAKEN WRAPPED. The setter
// holds the objective and the subjective allotment together to the
// server's storage. Two allotments whose sum passes 64 bits are more than
// any server has: here the objective one as it stands and a subjective
// one that brings the two to exactly 2^64, which is 0 in 64 bits. The
// setter refuses them in the words it refuses any allotment over the
// server's storage in, and the variables are what they were.
// THE SAME SUM, BY THE OTHER ROAD: `set_specs` holds the server's storage
// to what is allotted. With the two allotments in a row no setter wrote,
// it refuses the storage the server has, in its own words for that.
// WHAT THE TWO DID BEFORE (by reading; this test shows the first): the
// sum wrapped to 0, which is under any storage, so the setter took the
// allotments and kept a subjective one of some 1.8e19 bytes; and
// `set_specs` read the two stored ones as nothing allotted.
// FAULT THIS CATCHES: either sum added with a plain `+`, which the
// packages' release build does not check; a checked sum that fails in
// other words than its bound's.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn allotments_whose_sum_passes_64_bits_are_over_the_servers_storage(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    let vars = get_network_vars(&chain);
    let server = get_server_specs(&chain);
    assert!(vars.obj_storage_bytes > 0);
    let wraps = NetworkVariables {
        subj_storage_bytes: u64::MAX - vars.obj_storage_bytes + 1,
        ..vars.clone()
    };
    assert!(wraps.subj_storage_bytes >= vars.subj_storage_bytes);
    assert_eq!(
        wraps
            .obj_storage_bytes
            .wrapping_add(wraps.subj_storage_bytes),
        0
    );

    assert_error(
        set_variables(&chain, &wraps),
        "Total storage allocation must not exceed available server storage",
    );
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));
    goes_on(&chain)?;

    // (Set through the setter first, so that the row the test writes over
    // is one the service counted.)
    set_variables(&chain, &vars).get()?;
    write_raw(&mut chain, &wraps);
    assert_error(
        set_specs(&chain, &server),
        "Storage space cannot be decreased below what has already been allocated to the network",
    );
    goes_on(&chain)?;
    Ok(())
}

// A REPLAY FACTOR OF 0 IS REFUSED. Both capacities are divided by the
// factor (`NetworkSpecs::derive_net`, `derive_cpu`). The setter refuses 0
// with `Block replay factor must be greater than 0`; the variables and
// the capacities are what they were, and the chain makes a block and
// takes a transaction. The least factor, 1, is taken: nothing is divided
// away for replay, so the CPU capacity is the second less the system's
// share, and the bandwidth is more than it was.
// WHAT 0 DID BEFORE THE REFUSAL (by reading): the transaction that set it
// failed where the bandwidth is derived, by a division by zero and in no
// words of the service; nothing of it was kept.
// FAULT THIS CATCHES: a setter that fails for 0 in other words than the
// refusal's, or takes it; a refusal that also refuses 1.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_replay_factor_of_0_is_refused(chain: Chain) -> Result<(), psibase::Error> {
    let vars = get_network_vars(&chain);
    assert!(vars.block_replay_factor > 1);
    let before = specs(&chain);
    let with = |factor: u8| NetworkVariables {
        block_replay_factor: factor,
        ..vars.clone()
    };

    assert_error(
        set_variables(&chain, &with(0)),
        "Block replay factor must be greater than 0",
    );
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));
    let after = specs(&chain);
    assert_eq!(
        (after.cpu_ns, after.net_bps),
        (before.cpu_ns, before.net_bps)
    );
    goes_on(&chain)?;

    set_variables(&chain, &with(1)).get()?;
    let least = specs(&chain);
    assert_eq!(least.cpu_ns, SECOND - vars.per_block_sys_cpu_ns);
    assert!(
        least.net_bps > before.net_bps,
        "{} {}",
        least.net_bps,
        before.net_bps
    );
    goes_on(&chain)?;
    Ok(())
}

// AT THE LEAST CPU CAPACITY A CHAIN THAT BILLS STILL RUNS TRANSACTIONS, THE
// ONE THAT SETS THE CAPACITY AMONG THEM. With billing on, a transaction's
// time limit is what its payer's fuel affords and never more than the
// block's CPU capacity (`cpu_limit` in the service), and a node that
// makes blocks stops a transaction at its limit (`transaction timed out`).
// The tester's node makes blocks: these transactions run under that
// limit. Here the capacity is set to exactly the least, 50 ms; then
// another payer's transaction runs, and the setter's own is sent again
// and takes the capacity back to what it was.
// THIS TEST IS ON THE CLOCK, and it is meant to be: it is red, with
// `transaction timed out`, on a machine where one of these transactions
// takes longer than the least capacity. The least is to be many times
// what the setter's own transaction takes; the times the service was told
// are printed, to be read against it.
// (A tester's chain ends no run at a limit unless its test asks, so this
// one asks: `cut_runs`. No other test of the service is on the clock.)
// FAULT THIS CATCHES: a least capacity under what a transaction takes; a
// setter that refuses the least capacity itself.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn at_the_least_cpu_capacity_billed_transactions_run_and_it_can_be_set_again(
    chain: Chain,
) -> Result<(), psibase::Error> {
    chain.cut_runs(true);
    super::disk::setup(&chain);
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    let before = specs(&chain).cpu_ns;
    assert!(before > LEAST, "{before}");
    let largest = SECOND - LEAST * factor;
    let at_least = NetworkVariables {
        per_block_sys_cpu_ns: largest,
        ..vars.clone()
    };

    // The setter's own transaction at the capacity the chain starts with
    // (the variables as they are), for its time alone.
    set_variables(&chain, &vars).get()?;
    let unhurried = told_ns(&chain, PRODUCER_ACCOUNT);

    // Down to the least: this one still runs under the capacity before.
    set_variables(&chain, &at_least).get()?;
    assert_eq!(specs(&chain).cpu_ns, LEAST);
    let lowering = told_ns(&chain, PRODUCER_ACCOUNT);

    // Another payer's transaction, under the least capacity.
    let another = push_actions(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    assert!(
        another.error.is_none(),
        "a billed transaction at the least capacity: {:?}",
        another.error_text()
    );
    let another = told_ns(&chain, ALICE);

    // The setter again, under the least capacity: back to what it was.
    let again = set_variables(&chain, &vars);
    assert!(
        again.trace.error.is_none(),
        "the setter's transaction at the least capacity: {:?}",
        again.trace.error_text()
    );
    let raising = told_ns(&chain, PRODUCER_ACCOUNT);
    assert_eq!(specs(&chain).cpu_ns, before);
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));

    println!(
        "THE TIME THE SERVICE WAS TOLD, ns: the setter's transaction {unhurried} and {lowering} \
         at a capacity of {before}, and {raising} at the least capacity, {LEAST}; another \
         payer's transaction at the least capacity {another}. The least capacity is {} times \
         the largest of the setter's three.",
        LEAST / unhurried.max(lowering).max(raising).max(1)
    );
    Ok(())
}

// A CPU CAPACITY ONE NANOSECOND UNDER THE LEAST IS REFUSED WHERE THE
// VARIABLES ARE SET AND WHERE THE CAPACITY IS DERIVED, on a chain that
// bills, and nothing of it is kept. The setter refuses the share that
// leaves the least less 1 ns, in the words of the least capacity; the
// variables and the capacity are what they were. With that share in a row
// no setter wrote, `set_specs`, which derives the capacity again from the
// row as it is stored, fails in the same words and the capacity is what
// it was. With the largest share taken in such a row it is taken, and the
// capacity is exactly the least: the bound is the same figure at both
// places.
// FAULT THIS CATCHES: the least capacity held where the variables are set
// and not where the capacity is derived; held at two figures; refused in
// two different sets of words. (NOT the other way: held only where it is
// derived, the setter's road is refused all the same, in the same words,
// by the derivation that follows in the same action. No test can tell.)
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_cpu_capacity_under_the_least_is_refused_where_it_is_set_and_where_it_is_derived(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    super::disk::setup(&chain);
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    assert!(factor > 1, "{factor}");
    let before = specs(&chain).cpu_ns;
    let server = get_server_specs(&chain);
    let with = |share: u64| NetworkVariables {
        per_block_sys_cpu_ns: share,
        ..vars.clone()
    };
    let largest = SECOND - LEAST * factor;
    let under = largest + 1;
    assert_eq!((SECOND - under) / factor, LEAST - 1);

    assert_error(set_variables(&chain, &with(under)), UNDER_LEAST);
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));
    assert_eq!(specs(&chain).cpu_ns, before);

    // (Set through the setter first, so that the row the test writes over
    // is one the service counted.)
    set_variables(&chain, &vars).get()?;
    write_raw(&mut chain, &with(under));
    assert_error(set_specs(&chain, &server), UNDER_LEAST);
    assert_eq!(specs(&chain).cpu_ns, before);

    // (The test ends at the least capacity. No transaction of it runs
    // under that capacity: the one test that is on the clock is the one
    // before this.)
    write_raw(&mut chain, &with(largest));
    set_specs(&chain, &server).get()?;
    assert_eq!(specs(&chain).cpu_ns, LEAST);
    Ok(())
}

// AFTER A CPU CAPACITY OF 1 NS IS ASKED, ON A CHAIN THAT BILLS, BILLED
// TRANSACTIONS STILL RUN. The setter is asked for the share that leaves a
// block 1 ns. Whatever it answered, the next transaction of another payer
// runs, and so does the setter's own, sent again; only then is the answer
// read: the share was refused in the words of the least capacity, and the
// capacity is what it was.
// WHAT THIS IS RED BY WHERE THE SHARE IS TAKEN (the service before the
// least capacity; by reading the node, `set_max_cpu_time` and its
// watchdog, and not seen where this was written): the capacity is 1 ns,
// every billed transaction's limit is 1 ns, the tester's node stops each
// at once, and the first assert below fails with `transaction timed
// out`: no billed transaction runs from then on, the one that would set
// the share back among them, while blocks go on being made.
// FAULT THIS CATCHES: a setter that takes a capacity no transaction can
// run in.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn after_a_cpu_capacity_of_1_ns_is_asked_billed_transactions_still_run(
    chain: Chain,
) -> Result<(), psibase::Error> {
    super::disk::setup(&chain);
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    let before = specs(&chain).cpu_ns;
    let asked = set_variables(
        &chain,
        &NetworkVariables {
            per_block_sys_cpu_ns: SECOND - factor,
            ..vars.clone()
        },
    );

    let another = push_actions(&chain, vec![Wrapper::pack_from(ALICE).conf_buffer(None)]);
    assert!(
        another.error.is_none(),
        "a billed transaction after a CPU capacity of 1 ns was asked: {:?}",
        another.error_text()
    );
    let again = set_variables(&chain, &vars);
    assert!(
        again.trace.error.is_none(),
        "the setter's transaction after a CPU capacity of 1 ns was asked: {:?}",
        again.trace.error_text()
    );

    assert_error(asked, UNDER_LEAST);
    assert_eq!(specs(&chain).cpu_ns, before);
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));
    Ok(())
}

// A CPU BILLABLE UNIT OVER A BLOCK'S CPU CAPACITY IS REFUSED BY ITS SETTER,
// on a chain that bills. A transaction's time limit counts the WHOLE
// units that fit a block (`cpu_limit` in the service): with a unit over
// the capacity none fits, and every payer's limit is the 5 ms of leeway,
// whatever fuel it has. `cpu_min_unit` is asked for the capacity and 1
// ns. Whatever it answered, the next transaction of another payer runs,
// WITH THE LIMIT IT HAD BEFORE (a block's capacity: the payer affords a
// block); only then is the answer read: refused in the words of the
// unit, and the unit is what it was. A unit of exactly the capacity is
// taken, one unit fits a block, and the limit is still the block's.
// WHAT THIS IS RED BY WHERE THE UNIT IS TAKEN: the limit read after it
// is 5,000,000 ns, not the capacity.
// FAULT THIS CATCHES: a setter that takes a unit over the capacity, or
// refuses it in other words; one that refuses the capacity itself; a
// limit counted another way.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_cpu_unit_over_the_block_cpu_capacity_is_refused_by_its_setter(
    chain: Chain,
) -> Result<(), psibase::Error> {
    super::disk::setup(&chain);
    let capacity = specs(&chain).cpu_ns;
    let before = unit(&chain);
    assert!(before < capacity, "{before} {capacity}");
    let former = runs_with_limit(&chain, "before a unit was asked");
    assert_eq!(former, capacity, "the payer affords a block");

    let asked = set_unit(&chain, capacity + 1);
    assert_eq!(
        runs_with_limit(&chain, "after a unit over the capacity was asked"),
        former
    );
    assert_error(asked, UNIT_OVER);
    assert_eq!(unit(&chain), before);

    set_unit(&chain, capacity).get()?;
    assert_eq!(unit(&chain), capacity);
    assert_eq!(runs_with_limit(&chain, "at a unit of the capacity"), former);
    Ok(())
}

// A BLOCK CPU CAPACITY UNDER THE CPU BILLABLE UNIT IS REFUSED WHERE THE
// VARIABLES ARE SET, on a chain that bills. The unit is first set to
// exactly the capacity. Then `set_network_variables` is asked for a
// replay factor one higher, which would leave a block less than the unit
// (and more than the least capacity); and, at the factor there was, for a
// share of the second 1 ns higher, which would leave it 1 ns less than
// the unit. After each, whatever was answered, another payer's
// transaction runs with the limit it had before; then the answer is read:
// refused in the words of the unit, the variables and the capacity what
// they were. A share that leaves a block 1 ns MORE than the unit is
// taken.
// WHAT THIS IS RED BY WHERE THE FACTOR IS TAKEN: the limit read after it
// is 5,000,000 ns.
// FAULT THIS CATCHES: a setter of the variables that leaves a block less
// CPU than the unit, by either figure; one that refuses it in other
// words; one that takes no change of the variables once the unit is the
// capacity.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_cpu_capacity_under_the_billable_unit_is_refused_where_it_is_set(
    chain: Chain,
) -> Result<(), psibase::Error> {
    super::disk::setup(&chain);
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    let capacity = specs(&chain).cpu_ns;
    assert_eq!(capacity, (SECOND - vars.per_block_sys_cpu_ns) / factor);
    set_unit(&chain, capacity).get()?;
    let former = runs_with_limit(&chain, "at a unit of the capacity");
    assert_eq!(former, capacity, "the payer affords a block");

    let higher_factor = NetworkVariables {
        block_replay_factor: (factor + 1) as u8,
        ..vars.clone()
    };
    let with = |share: u64| NetworkVariables {
        per_block_sys_cpu_ns: share,
        ..vars.clone()
    };
    let higher_share = with(vars.per_block_sys_cpu_ns + 1);
    let left = |asked: &NetworkVariables| {
        (SECOND - asked.per_block_sys_cpu_ns) / asked.block_replay_factor as u64
    };
    assert!(left(&higher_factor) < capacity && left(&higher_factor) > LEAST);
    assert_eq!(left(&higher_share), capacity - 1);

    for asked in [&higher_factor, &higher_share] {
        let answer = set_variables(&chain, asked);
        assert_eq!(
            runs_with_limit(&chain, "after a capacity under the unit was asked"),
            former,
            "{:?}",
            figures(asked)
        );
        assert_error(answer, UNIT_OVER);
        assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));
        assert_eq!(specs(&chain).cpu_ns, capacity);
    }

    let lower_share = with(vars.per_block_sys_cpu_ns - factor);
    assert_eq!(left(&lower_share), capacity + 1);
    set_variables(&chain, &lower_share).get()?;
    assert_eq!(specs(&chain).cpu_ns, capacity + 1);
    assert_eq!(unit(&chain), capacity);
    Ok(())
}

// A STORED ROW NO SETTER WROTE THAT LEAVES A BLOCK LESS CPU THAN THE
// BILLABLE UNIT FAILS WHERE THE CAPACITY IS DERIVED, on a chain that
// bills. The unit is the capacity. With a replay factor one higher in a
// row the test writes, `set_specs`, which derives the capacity again from
// the row as it is stored, is sent. Whatever it answered, another payer's
// transaction runs with the limit it had before; then the answer is read:
// refused in the same words as by the two setters, and the capacity is
// what it was. With the row as a setter leaves it the same specs are
// taken.
// WHAT THIS IS RED BY WHERE THE DERIVATION TAKES IT: the limit read after
// it is 5,000,000 ns.
// FAULT THIS CATCHES: the unit held to the capacity by the setters only;
// held in other words where the capacity is derived.
#[psibase::test_case(packages("VirtualServer", "StagedTx", "TestStorage"))]
fn a_stored_capacity_under_the_billable_unit_fails_where_it_is_derived(
    mut chain: Chain,
) -> Result<(), psibase::Error> {
    super::disk::setup(&chain);
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    let server = get_server_specs(&chain);
    // (Set through the setter first, so that the row the test writes over
    // is one the service counted.)
    set_variables(&chain, &vars).get()?;
    let capacity = specs(&chain).cpu_ns;
    set_unit(&chain, capacity).get()?;
    let former = runs_with_limit(&chain, "at a unit of the capacity");
    assert_eq!(former, capacity, "the payer affords a block");

    let higher_factor = NetworkVariables {
        block_replay_factor: (factor + 1) as u8,
        ..vars.clone()
    };
    assert!((SECOND - vars.per_block_sys_cpu_ns) / (factor + 1) > LEAST);
    write_raw(&mut chain, &higher_factor);
    let answer = set_specs(&chain, &server);
    assert_eq!(
        runs_with_limit(&chain, "after a stored capacity under the unit was derived"),
        former
    );
    assert_error(answer, UNIT_OVER);
    assert_eq!(specs(&chain).cpu_ns, capacity);

    write_raw(&mut chain, &vars);
    set_specs(&chain, &server).get()?;
    assert_eq!(specs(&chain).cpu_ns, capacity);
    Ok(())
}
