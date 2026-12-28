//! The limits on calls between services, as the producers set them and
//! with billing on (gofractally/psibase#2409).
//!
//! The limits are set by `transact`'s own actions, and nobody but the
//! producers acts for `transact`: a staged transaction, the producers'
//! authority (here also with a producer whose own authority is delegated to
//! another account), the setter, and the write of the row (which is not a
//! call: gofractally/psibase#2437). That path has a depth and
//! opens services like any other, so a
//! limit below what it needs could never be raised again. The floors of the
//! limits (`ConfigRow::CALL_DEPTH_FLOOR`, `SERVICES_PER_TRANSACTION_FLOOR`)
//! are what this measures plus a margin (depth 3 and 10 services, against 8
//! and 16), and the node refuses a row below them whoever writes it. The numbers are held here: if the path grows
//! deeper or wider, this says the floors have to move.

use super::helpers::{buy_fuel, initial_setup, send, FEES};
use super::query::get_user_resources;
use crate::Wrapper;
use psibase::services::{accounts, auth_delegate, transact};
use psibase::{
    account, method, tester::PRODUCER_ACCOUNT, AccountNumber, Action, ActionTrace, ConfigRow,
    InnerTraceEnum, Push, SignedTransaction, Transaction, TransactionTrace,
};
use std::collections::BTreeSet;

fn children(atrace: &ActionTrace) -> impl Iterator<Item = &ActionTrace> {
    atrace
        .inner_traces
        .iter()
        .filter_map(|inner| match &inner.inner {
            InnerTraceEnum::ActionTrace(child) => Some(child),
            _ => None,
        })
}

/// How many calls were open at the deepest point, below the action the node
/// started: what `maxCallDepth` limits.
fn call_depth(trace: &TransactionTrace) -> u32 {
    fn chain(atrace: &ActionTrace) -> u32 {
        1 + children(atrace).map(chain).max().unwrap_or(0)
    }
    trace.action_traces.iter().map(chain).max().unwrap_or(1) - 1
}

/// The depth at which `service` runs `method`, if it does.
fn depth_of(
    trace: &TransactionTrace,
    service: AccountNumber,
    method: psibase::MethodNumber,
) -> Option<u32> {
    fn find(
        atrace: &ActionTrace,
        at: u32,
        service: AccountNumber,
        method: psibase::MethodNumber,
    ) -> Option<u32> {
        let own =
            (atrace.action.service == service && atrace.action.method == method).then_some(at);
        children(atrace)
            .filter_map(|c| find(c, at + 1, service, method))
            .max()
            .or(own)
    }
    trace
        .action_traces
        .iter()
        .filter_map(|a| find(a, 0, service, method))
        .max()
}

/// The service a table is opened through, where the open is not of the
/// service's own rows (those are opened from the handles a service starts
/// with, which is no call: see `a_write_costs_no_call_depth`). A service
/// that asks it for a handle calls it without a run-mode flag, and it is
/// counted towards `maxServicesPerTransaction` like any service called.
const DB: AccountNumber = account!("db");

/// The service asked for the time a run took (by `transact`; a run's
/// limit is no call of it: this service answers it to `transact`, which
/// sets it). It is asked IN ANOTHER RUN MODE (RPC), and
/// the names called in another run mode are not counted towards
/// `maxServicesPerTransaction`: they have a count of their own
/// (doc/consensus/service-count.md, "Calls in another run mode").
const CPU_LIMIT: AccountNumber = account!("cpu-limit");

/// The distinct services in a trace, by name: those the transaction
/// opened, and those calls in another run mode opened. A trace does not
/// say which run mode a call was made in.
fn services(trace: &TransactionTrace) -> BTreeSet<AccountNumber> {
    fn walk(atrace: &ActionTrace, seen: &mut BTreeSet<AccountNumber>) {
        seen.insert(atrace.action.service);
        children(atrace).for_each(|c| walk(c, seen));
    }
    let mut seen = BTreeSet::new();
    trace.action_traces.iter().for_each(|a| walk(a, &mut seen));
    seen
}

/// The actions of `service` that a trace shows called, by name.
fn actions_of(trace: &TransactionTrace, service: AccountNumber) -> BTreeSet<String> {
    fn walk(atrace: &ActionTrace, service: AccountNumber, seen: &mut BTreeSet<String>) {
        if atrace.action.service == service {
            seen.insert(atrace.action.method.to_string());
        }
        children(atrace).for_each(|c| walk(c, service, seen));
    }
    let mut seen = BTreeSet::new();
    trace
        .action_traces
        .iter()
        .for_each(|a| walk(a, service, &mut seen));
    seen
}

/// Billing on, as `helpers::enable_billing` turns it on, with fuel for
/// alice too: whoever sends a transaction pays for it, and fuel is bought
/// between the billing token being named and billing starting.
fn billing_on(chain: &psibase::Chain, token: psibase::services::token_types::TID) {
    let alice = account!("alice");
    Wrapper::push(chain).init().get().unwrap();
    let auth_prod = chain.login(PRODUCER_ACCOUNT, Wrapper::SERVICE).unwrap();
    chain.finish_block();
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .init_billing(FEES, token)
        .get()
        .unwrap();
    let buffer = get_user_resources(chain, PRODUCER_ACCOUNT, &auth_prod)
        .unwrap()
        .bufferCapacity
        .quantity
        .value;
    send(chain, token, alice, PRODUCER_ACCOUNT, buffer)
        .get()
        .unwrap();
    buy_fuel(chain, token, PRODUCER_ACCOUNT, PRODUCER_ACCOUNT, buffer)
        .get()
        .unwrap();
    buy_fuel(chain, token, alice, alice, buffer).get().unwrap();
    send(chain, token, alice, PRODUCER_ACCOUNT, 50_000_0000)
        .get()
        .unwrap();
    chain
        .propose::<Wrapper>(PRODUCER_ACCOUNT, Wrapper::SERVICE)
        .enable_billing()
        .get()
        .unwrap();
}

const NEST: AccountNumber = account!("nest");

/// TestService::Nest (packages/psibase_tests): nest(n) calls itself n deep
/// and writes a row at the bottom.
fn nest(chain: &psibase::Chain, service: AccountNumber, n: u32) -> TransactionTrace {
    chain.start_block();
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            sender: account!("alice"),
            service,
            method: method!("nest"),
            rawData: psio::to_pssz(&(n, false, false, 0u32)).into(),
        }],
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    })
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn the_producers_set_the_call_limits_with_billing_on(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let token = initial_setup(&chain)?;
    billing_on(&chain, token);
    chain.finish_block();

    let set_depth = |proposer: AccountNumber, depth: u32| {
        chain
            .propose::<transact::Wrapper>(proposer, transact::SERVICE)
            .setMaxCallDepth(depth)
    };
    let set_services = |proposer: AccountNumber, count: u32| {
        chain
            .propose::<transact::Wrapper>(proposer, transact::SERVICE)
            .setMaxServicesPerTransaction(count)
    };
    let measured =
        |what: &str, trace: &TransactionTrace| {
            let (k, names) = (call_depth(trace), services(trace));
            println!(
            "GOVERNANCE {what}: call depth {k}, services in the trace {}, the setter at depth {:?}",
            names.len(),
            depth_of(trace, transact::SERVICE, method!("setMaxCallDepth"))
                .or(depth_of(trace, transact::SERVICE, method!("setMaxServicesPerTransaction")))
        );
            println!(
                "GOVERNANCE {what}: the names {:?}; the actions of {CPU_LIMIT} called {:?}",
                names
                    .iter()
                    .map(|name| name.to_string())
                    .collect::<Vec<_>>(),
                actions_of(trace, CPU_LIMIT)
            );
            // THE ONE NAME THAT IS NOT COUNTED, BY NAME: the trace shows it,
            // and every call of it is the one that is made in another run
            // mode.
            assert!(
                names.contains(&CPU_LIMIT),
                "{what}: {CPU_LIMIT} is not in the trace"
            );
            // (a method's own text, as `actions_of` reads it from the
            // trace: a method number says its name in lower case)
            let asked = BTreeSet::from([method!("getCpuTime").to_string()]);
            assert_eq!(
                actions_of(trace, CPU_LIMIT),
                asked,
                "{what}: {CPU_LIMIT} is called for more than the time of a run"
            );
            // (and `db`, through which a table is opened, is in every one
            // of them, and counted)
            assert!(names.contains(&DB), "{what}: {DB} is not in the trace");
            let counted = names.iter().filter(|name| **name != CPU_LIMIT).count();
            (k, counted)
        };

    // The path as it is: one producer, its own authority.
    let plain = set_depth(PRODUCER_ACCOUNT, ConfigRow::CALL_DEPTH_CEILING);
    plain.trace.clone().ok()?;
    let (k_plain, s_plain) = measured("producer proposes", &plain.trace);

    // A producer whose authority is delegated to another account, which
    // proposes for it.
    auth_delegate::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .setOwner(alice)
        .get()?;
    accounts::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .setAuthServ(auth_delegate::SERVICE)
        .get()?;
    chain.finish_block();
    let delegated = set_depth(alice, ConfigRow::CALL_DEPTH_CEILING);
    delegated.trace.clone().ok()?;
    let (k_delegated, s_delegated) = measured("the producer's owner proposes", &delegated.trace);
    let wide = set_services(alice, ConfigRow::DEFAULT_SERVICES_PER_TRANSACTION);
    wide.trace.clone().ok()?;
    let (k_wide, s_wide) = measured("the producer's owner proposes the other limit", &wide.trace);

    let k = k_plain.max(k_delegated).max(k_wide);
    let s = s_plain.max(s_delegated).max(s_wide);
    println!("GOVERNANCE needs: call depth {k}, services counted {s}");
    // What the floors were chosen from. If either of these fails the path
    // has grown and the floors must be looked at again.
    // (3: the setter runs at depth 2 and calls one level below itself. Its
    // write is not a call, whether the row grows or keeps its size
    // (gofractally/psibase#2437); it was 5, 4 and 5 when a write that grew
    // a row was three calls deep.)
    assert_eq!((k_plain, k_delegated, k_wide), (3, 3, 3));
    // 10 NAMES ARE COUNTED: the 11 names the widest of the three traces
    // shows, less `cpu-limit`, which is only called in another run mode
    // (see `CPU_LIMIT`; `measured` holds that it is there and what it is
    // called for). `db` is one of the 10. This is the transaction's
    // service count of
    // doc/consensus/service-count.md, "The floor, and objective
    // callbacks", and of the comment at the floor in `nativeTables.hpp`:
    // both say 10, and 6 to spare under the floor of 16.
    // (11 while the price adjusters were records of another service,
    // which every billed transaction called for a price:
    // gofractally/psibase#2599.)
    assert_eq!(s, 10, "the names counted");
    assert!(
        k < ConfigRow::CALL_DEPTH_FLOOR,
        "the floor leaves no margin over {k}"
    );
    assert!(
        (s as u32) < ConfigRow::SERVICES_PER_TRANSACTION_FLOOR,
        "the floor leaves no margin over {s}"
    );

    // Below the floors: refused, by the service with the number.
    let low = set_depth(alice, ConfigRow::CALL_DEPTH_FLOOR - 1);
    assert!(low
        .trace
        .error_text()
        .unwrap_or_default()
        .contains("maxCallDepth must be at least"));
    let low = set_services(alice, ConfigRow::SERVICES_PER_TRANSACTION_FLOOR - 1);
    assert!(low
        .trace
        .error_text()
        .unwrap_or_default()
        .contains("maxServicesPerTransaction must be at least"));

    // Both at their floors, by the real path; and from there the same path
    // raises them again.
    set_depth(alice, ConfigRow::CALL_DEPTH_FLOOR).get()?;
    chain.finish_block();
    set_services(alice, ConfigRow::SERVICES_PER_TRANSACTION_FLOOR).get()?;
    chain.finish_block();
    set_depth(alice, ConfigRow::CALL_DEPTH_FLOOR + 1).get()?;
    chain.finish_block();
    set_depth(alice, ConfigRow::CALL_DEPTH_FLOOR).get()?;
    chain.finish_block();
    set_services(alice, ConfigRow::DEFAULT_SERVICES_PER_TRANSACTION).get()?;
    chain.finish_block();
    set_depth(alice, ConfigRow::CALL_DEPTH_CEILING).get()?;
    chain.finish_block();
    Ok(())
}

/// How deep a service's own calls may go on a chain with this service, as
/// numbers. A service's first action runs at call depth 1 and nest(n)'s
/// bottom at n + 1. A WRITE IS NOT A CALL (gofractally/psibase#2437): the
/// node counts what a write stores and tells nobody, so a service may
/// write at the deepest call there is, whether the write makes a row or
/// leaves one its size, and nothing is called below it. (Before, a write
/// that made a row needed three levels below the service that wrote.)
/// That is the same with billing on and off.
///
/// The bottom opens its table before it writes, and that is no call
/// either: the service library answers the open of a service's own rows
/// from the handle the service starts with (gofractally/psibase#3406), the
/// C++ library as the Rust one. So nest(13) is the deepest applied, with
/// its bottom at call depth 14, the limit itself. (It was nest(12) while
/// the C++ library asked the database service for that open, one level
/// below the bottom.)
#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn a_write_costs_no_call_depth(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = initial_setup(&chain)?;
    let data = std::env::var("PSIBASE_DATADIR").expect("PSIBASE_DATADIR");
    let code = std::fs::read(format!("{data}/../../Nest.wasm"))
        .expect("Nest.wasm, built with the tree's tests");
    // The service under seven names: one to find the depth with, and one
    // for each first write.
    let fresh = [
        account!("nestb"),
        account!("nestc"),
        account!("nestd"),
        account!("neste"),
        account!("nestf"),
        account!("nestg"),
    ];
    chain.deploy_service(NEST, &code)?;
    for name in fresh {
        chain.deploy_service(name, &code)?;
    }
    chain.finish_block();

    // The deepest nest(n) applied by a service that has its row already.
    let deepest = |chain: &psibase::Chain| {
        let mut most = 0;
        loop {
            let trace = nest(chain, NEST, most + 1);
            match trace.error_text() {
                None => most += 1,
                Some(e) => {
                    assert!(
                        e.contains("call depth exceeded: at most 14 nested calls"),
                        "{e}"
                    );
                    return most;
                }
            }
            assert!(most < 20);
        }
    };
    // (the depth of the bottom, whether it was applied, the calls below
    // the bottom) of a service's first write, with its bottom at call
    // depth n + 1
    let first_write = |chain: &psibase::Chain, service: AccountNumber, n: u32| {
        let trace = nest(chain, service, n);
        let error = trace.error_text();
        if let Some(e) = &error {
            assert!(
                e.contains("call depth exceeded: at most 14 nested calls"),
                "{e}"
            );
        }
        fn deepest_path(a: &ActionTrace, path: &mut Vec<String>, best: &mut Vec<String>) {
            path.push(format!("{}::{}", a.action.service, a.action.method));
            if path.len() > best.len() {
                *best = path.clone();
            }
            children(a).for_each(|c| deepest_path(c, path, best));
            path.pop();
        }
        let mut path = vec![];
        trace
            .action_traces
            .iter()
            .for_each(|a| deepest_path(a, &mut vec![], &mut path));
        let bottom = depth_of(&trace, service, method!("nest")).unwrap();
        (
            bottom,
            error.is_none(),
            path[(bottom as usize + 1).min(path.len())..].to_vec(),
        )
    };
    // A write that makes a row is applied as deep as one that leaves a row
    // its size: at the bottom of the deepest nest there is. Nothing of
    // the transaction service or of this one is called below it.
    let no_billing_below = |below: &[String]| {
        assert!(
            !below
                .iter()
                .any(|call| call.starts_with("transact::") || call.starts_with("vserver::")),
            "{below:?}"
        );
    };

    assert_eq!(deepest(&chain), 13);
    let (bottom, applied, below) = first_write(&chain, fresh[0], 13);
    assert_eq!((bottom, applied), (14, true), "{below:?}");
    no_billing_below(&below);
    assert_eq!(first_write(&chain, fresh[1], 14).1, false);

    billing_on(&chain, token);
    chain.finish_block();
    // The same with billing on.
    assert_eq!(deepest(&chain), 13);
    let (bottom, applied, below) = first_write(&chain, fresh[3], 13);
    assert_eq!((bottom, applied), (14, true), "{below:?}");
    no_billing_below(&below);
    assert_eq!(first_write(&chain, fresh[4], 14).1, false);
    Ok(())
}
