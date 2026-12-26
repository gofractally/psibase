//! NO SETTING OF THE NETWORK'S VARIABLES STOPS THE CHAIN, AND NO SUM OR
//! DIFFERENCE OF THEM WRAPS.
//!
//! A block's capacities are derived from the variables
//! (`NetworkSpecs::update`), and every block's start divides the use of the
//! block before by them (`RateLimitPricing::new_block`). The packages'
//! release build does not check arithmetic: a difference below zero wraps
//! to a huge capacity, and a capacity of 0 is a division by zero in the
//! start of every block from then on, which no transaction could mend.
//!
//! WHO SETS THEM: `set_network_variables` and `set_specs` are the service's
//! own to send (a transaction of its account; here one the producer
//! stages). Nobody else's is taken.
//!
//! A ROW NO SETTER WROTE: where a test holds what the service does with a
//! stored row a setter would have refused, it writes the row in the chain's
//! state directly, between two blocks (`write_raw`).

use super::helpers::assert_error;
use super::query::{get_network_vars, get_server_specs};
use crate::tables::tables::{
    NetworkSpecs, NetworkSpecsTable, NetworkVariables, NetworkVariablesTable, ServerSpecs,
};
use crate::Wrapper;
use psibase::{tester::PRODUCER_ACCOUNT, Chain, ChainEmptyResult, DbId, Push, Table};

/// A second, in nanoseconds: what a block's CPU capacity is taken out of.
const SECOND: u64 = 1_000_000_000;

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

// THE SYSTEM'S SHARE OF THE SECOND LEAVES A BLOCK AT LEAST A NANOSECOND OF
// CPU. A block's CPU capacity is what is left of the second after
// `per_block_sys_cpu_ns`, divided by the replay factor. The setter
// refuses a share that leaves less than 1 ns after the division, with
// `per_block_sys_cpu_ns leaves the network no CPU time`: one above the
// second and the largest 64-bit number (the difference would be below
// zero), the second itself, a nanosecond under it, and one over the
// largest share taken (each leaves 0 after the division). After each
// refusal the variables and the capacity are what they were, and the chain
// makes a block and takes a transaction. The largest share taken is the
// second less the factor, which leaves exactly 1 ns; it and the one under
// it are taken, and the chain starts blocks and takes transactions at a
// capacity of 1.
// AT A CAPACITY OF 1 NS THE TEST MAKES THREE BLOCKS AND NO MORE. Such a
// capacity is taken, and it is no working setting. Use is far over it, so
// the price of CPU rises at the start of every block: by up to some 8,200
// times a block (by reading `diff-adj`: as many steps of the doubling
// rate as the use, held at 2^32 - 1 parts per million of the capacity,
// has target maxima in it). Within five blocks or so the price can be
// the largest 64-bit number, and there a transaction of more than one
// billable unit fails with `CPU usage overflow`, until the price has
// fallen again. After three blocks it is far under that.
// WHAT A REFUSED SHARE DID BEFORE THE REFUSAL (by reading; this test shows
// the first): above the second it was taken and the capacity wrapped, to
// some 3.7e18 ns for one above it; at the second, and under it by less
// than the factor, it was taken, the capacity was 0, and the start of the
// next block failed by a division by zero, as every start after it would.
// FAULT THIS CATCHES: a setter that takes such a share; one that refuses
// it in other words, or only where the capacity is derived; a bound that
// is the second and not the second less the factor (a share just under the
// second would be taken); a bound one too low (the largest share would be
// refused); a setter anybody may send.
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_systems_share_of_the_second_leaves_a_block_cpu_time(
    chain: Chain,
) -> Result<(), psibase::Error> {
    const REFUSED: &str = "per_block_sys_cpu_ns leaves the network no CPU time";
    let vars = get_network_vars(&chain);
    let factor = vars.block_replay_factor as u64;
    assert!(factor > 1, "{factor}");
    let before = specs(&chain).cpu_ns;
    assert_eq!(before, (SECOND - vars.per_block_sys_cpu_ns) / factor);
    assert!(before > 1, "{before}");
    let with = |share: u64| NetworkVariables {
        per_block_sys_cpu_ns: share,
        ..vars.clone()
    };

    // The largest share that leaves a block a nanosecond.
    let largest = SECOND - factor;
    for share in [SECOND + 1, u64::MAX, SECOND, SECOND - 1, largest + 1] {
        assert_error(set_variables(&chain, &with(share)), REFUSED);
        assert_eq!(
            figures(&get_network_vars(&chain)),
            figures(&vars),
            "{share}"
        );
        assert_eq!(specs(&chain).cpu_ns, before, "{share}");
        goes_on(&chain)?;
    }

    // Not the producer, who pays for the staged transaction that sets it.
    assert_error(
        Wrapper::push_from(&chain, PRODUCER_ACCOUNT).set_network_variables(with(largest)),
        "Unauthorized",
    );
    assert_eq!(figures(&get_network_vars(&chain)), figures(&vars));

    // One under the bound, and the bound: each is taken and leaves 1 ns.
    // Each of the three calls is followed by the start of a block at that
    // capacity (the library starts one after every call): the three
    // blocks, see above. The second and the third call are taken in such
    // a block.
    set_variables(&chain, &with(largest - 1)).get()?;
    assert_eq!(get_network_vars(&chain).per_block_sys_cpu_ns, largest - 1);
    assert_eq!(specs(&chain).cpu_ns, 1);
    set_variables(&chain, &with(largest)).get()?;
    assert_eq!(get_network_vars(&chain).per_block_sys_cpu_ns, largest);
    assert_eq!(specs(&chain).cpu_ns, 1);
    Wrapper::push(&chain).is_billing_enabled().get()?;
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
