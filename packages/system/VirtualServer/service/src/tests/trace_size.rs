//! What a billed transaction leaves in its trace, and how many token
//! movements settling it makes (gofractally/psibase#2315, #2325).
//!
//! The trace of a transaction holds one entry for every call a service
//! makes. Billing adds calls: `transact` names the payer, charges
//! bandwidth and CPU and settles (a write is no call:
//! gofractally/psibase#2437); and settlement may move tokens. This prints where the entries and the bytes are,
//! for one plain transfer with billing off and with it on, and holds the
//! number of token movements to what the design says: one per payer.

use super::helpers::{buy_fuel, enable_billing, initial_setup, send, Tokens};
use crate::Wrapper;
use psibase::{
    account, tester::PRODUCER_ACCOUNT, ActionTrace, InnerTraceEnum, Push, TransactionTrace,
};
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy)]
struct Family {
    count: usize,
    packed: usize,
    json: usize,
}

fn children(atrace: &ActionTrace) -> impl Iterator<Item = &ActionTrace> {
    atrace
        .inner_traces
        .iter()
        .filter_map(|inner| match &inner.inner {
            InnerTraceEnum::ActionTrace(child) => Some(child),
            _ => None,
        })
}

/// Each entry's own bytes (its size less its children's), by the call it is.
fn walk(atrace: &ActionTrace, families: &mut BTreeMap<String, Family>) -> (usize, usize) {
    let packed = psio::to_pssz(atrace).len();
    let json = psio::to_ijson(atrace).len();
    let (mut inner_packed, mut inner_json) = (0, 0);
    for child in children(atrace) {
        let (p, j) = walk(child, families);
        inner_packed += p;
        inner_json += j;
    }
    let name = format!(
        "{} => {}::{}",
        atrace.action.sender, atrace.action.service, atrace.action.method
    );
    let family = families.entry(name).or_default();
    family.count += 1;
    family.packed += packed.saturating_sub(inner_packed);
    family.json += json.saturating_sub(inner_json);
    (packed, json)
}

struct Measured {
    entries: usize,
    packed: usize,
    json: usize,
    movements: usize,
}

fn measure(label: &str, trace: &TransactionTrace) -> Measured {
    let mut families = BTreeMap::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut families);
    }
    let entries = families.values().map(|f| f.count).sum();
    let packed = psio::to_pssz(trace).len();
    let json = psio::to_ijson(trace).len();
    println!(
        "--- trace of {label}: {entries} entries, {packed} bytes packed, {json} bytes as JSON ---"
    );
    let mut rows: Vec<_> = families.iter().collect();
    rows.sort_by_key(|(_, f)| std::cmp::Reverse(f.json));
    println!("{:>6} {:>9} {:>9}  call", "count", "packed", "json");
    for (name, f) in rows {
        println!("{:>6} {:>9} {:>9}  {name}", f.count, f.packed, f.json);
    }
    let movements = families
        .iter()
        .filter(|(name, _)| name.contains("=> tokens::transfer") && name.starts_with("vserver "))
        .map(|(_, f)| f.count)
        .sum();
    Measured {
        entries,
        packed,
        json,
        movements,
    }
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_billed_transfer_moves_no_tokens_at_settlement(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let alice = account!("alice");
    let bob = account!("bob");

    // Billing off: the same transfer, for comparison.
    let created = Tokens::push_from(&chain, alice).create(
        psibase::services::token_types::Precision::new(2).unwrap(),
        1_000_000u64.into(),
    );
    let create_off = measure("tokens.create, billing off", &created.trace);
    created.get()?;
    println!(
        "tokens.create, billing off: entries {}, packed {}, JSON {}",
        create_off.entries, create_off.packed, create_off.json
    );
    let unbilled = send(&chain, token, alice, bob, 1);
    unbilled.get()?;
    let off = measure("a transfer, billing off", &unbilled.trace);
    assert_eq!(off.movements, 0);

    enable_billing(&chain, token)?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, alice, 1_000_0000).get()?;
    buy_fuel(&chain, token, PRODUCER_ACCOUNT, bob, 1_000_0000).get()?;
    // Past the first settlements, which open escrows.
    send(&chain, token, alice, bob, 1).get()?;
    chain.finish_block();

    // Creating a token writes more rows than a transfer does: every one of
    // them is a call from the node to `transact` and on to this service.
    let created = Tokens::push_from(&chain, alice).create(
        psibase::services::token_types::Precision::new(2).unwrap(),
        1_000_000u64.into(),
    );
    let create = measure("tokens.create, billing on", &created.trace);
    created.get()?;
    println!(
        "tokens.create, billing on: entries {}, packed {}, JSON {}",
        create.entries, create.packed, create.json
    );

    let billed = send(&chain, token, alice, bob, 1);
    billed.get()?;
    let on = measure("a transfer, billing on", &billed.trace);
    println!(
        "billing on / off: entries {} / {}, packed {} / {}, JSON {} / {}; movements at settlement: {}",
        on.entries, off.entries, on.packed, off.packed, on.json, off.json, on.movements
    );
    let _ = (Tokens::SERVICE, Wrapper::SERVICE);
    assert_eq!(MOVEMENTS_PER_PLAIN_TRANSFER, on.movements);
    // Billing may not multiply what a transaction leaves in its trace.
    assert!(
        on.entries <= 2 * off.entries && on.packed <= 2 * off.packed,
        "a billed transfer's trace is more than twice an unbilled one's"
    );
    Ok(())
}

/// The token movements settling one plain transfer between two funded
/// accounts makes: none. Its cost comes off the payer's credit, in this
/// service's own row (gofractally/psibase#2408; it was 1, the payer's fuel
/// to this service's balance).
const MOVEMENTS_PER_PLAIN_TRANSFER: usize = 0;
