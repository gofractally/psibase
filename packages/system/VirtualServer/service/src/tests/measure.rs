//! WHAT BILLING ADDS TO A PLAIN TRANSFER (gofractally/psibase#2445): the
//! events the billing service emits, and the time a transfer takes, for a
//! transfer that makes a new row and for one that changes rows in place.
//!
//! The figures are printed; the events are also held (billing is passive:
//! an ordinary transaction emits one UI event to its payer and nothing
//! else). The timing runs only when `VSERVER_MEASURE` is set: it is long.
//!
//! With the temporary instrumentation of `kvtrace` (not in the tree) the
//! rows the service read and wrote in each of its calls are printed too.

use super::helpers::{buy_fuel, enable_billing, initial_setup, send};
use crate::Wrapper;
use psibase::services::token_types::TID;
use psibase::{account, tester::PRODUCER_ACCOUNT, AccountNumber, ActionTrace, Chain, InnerTraceEnum, TransactionTrace};

fn name(i: usize) -> AccountNumber {
    let letters = |mut n: usize| {
        let mut s = String::new();
        for _ in 0..4 {
            s.push((b'a' + (n % 26) as u8) as char);
            n /= 26;
        }
        s
    };
    format!("rcp{}", letters(i)).parse().unwrap()
}

/// The rows this service read and wrote, by its call, as the temporary
/// instrumentation wrote them to the console. Nothing without it.
fn rows(trace: &TransactionTrace) -> Vec<(String, Vec<String>)> {
    fn walk(atrace: &ActionTrace, out: &mut Vec<(String, Vec<String>)>) {
        let own = atrace.action.service == Wrapper::SERVICE;
        let mut lines = Vec::new();
        for inner in &atrace.inner_traces {
            match &inner.inner {
                InnerTraceEnum::ConsoleTrace(console) if own => {
                    lines.extend(console.console.to_string().lines().filter(|l| l.starts_with("KV ")).map(str::to_string))
                }
                _ => {}
            }
        }
        if own {
            out.push((atrace.action.method.to_string(), lines));
        }
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, out);
            }
        }
    }
    let mut out = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, &mut out);
    }
    out
}

/// Every call any service made of another, in order: `sender => service::method`.
fn calls(trace: &TransactionTrace) -> Vec<String> {
    fn walk(atrace: &ActionTrace, depth: usize, out: &mut Vec<String>) {
        let a = &atrace.action;
        out.push(format!("{}{} => {}::{}", "  ".repeat(depth), a.sender, a.service, a.method));
        for inner in &atrace.inner_traces {
            if let InnerTraceEnum::ActionTrace(child) = &inner.inner {
                walk(child, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    for atrace in &trace.action_traces {
        walk(atrace, 0, &mut out);
    }
    out
}

/// Whether an event of this service is one of a block's start and not of
/// a transaction: the UI event to everybody (event bit 2), the summary of
/// every 10 blocks, a bar that closed. A transaction's own are the billing
/// record: the UI event to its payer (event bit 1) and the history event
/// `billed`.
fn of_the_block(event: &psibase::EmittedEvent) -> bool {
    let bytes = &event.event;
    let body = 2 + u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let bit = u64::from_le_bytes(bytes[body + 10..body + 18].try_into().unwrap()) & ((1u64 << 56) - 1);
    let method = u64::from_le_bytes(bytes[body + 20..body + 28].try_into().unwrap());
    !(event.kind == 0 && bit == 1) && !(event.kind != 0 && method == psibase::MethodNumber::from("billed").value)
}

/// (events of this service in a transaction, their bytes, events of any
/// service, their bytes, the kind and size of each of this service's).
fn events(chain: &Chain) -> (usize, usize, usize, usize, Vec<(u32, usize)>) {
    chain.finish_block();
    let all: Vec<_> = chain.take_events().into_iter().filter(|e| !(e.service == Wrapper::SERVICE && of_the_block(e))).collect();
    let own: Vec<_> = all.iter().filter(|e| e.service == Wrapper::SERVICE).collect();
    (
        own.len(),
        own.iter().map(|e| e.event.len()).sum(),
        all.len(),
        all.iter().map(|e| e.event.len()).sum(),
        own.iter().map(|e| (e.kind, e.event.len())).collect(),
    )
}

fn describe(label: &str, chain: &Chain, trace: &TransactionTrace) -> (usize, usize) {
    assert!(trace.error.is_none(), "{label}: {:?}", trace.error_text());
    let (own, own_bytes, all, all_bytes, kinds) = events(chain);
    println!("MEASURE {label}: billing events {own} ({own_bytes} bytes; kind 0 is a UI event, 1 a history event: {kinds:?}); all events {all} ({all_bytes} bytes)");
    if let Some(settled) = trace.storage_settled() {
        println!("MEASURE {label}: stored {settled:?}");
    }
    let by_call = rows(trace);
    let (mut gets, mut puts) = (0, 0);
    for (method, lines) in &by_call {
        gets += lines.iter().filter(|l| l.starts_with("KV get") || l.starts_with("KV greater")).count();
        puts += lines.iter().filter(|l| l.starts_with("KV put") || l.starts_with("KV remove")).count();
        println!("MEASURE {label}: vserver::{method}: {}", if lines.is_empty() { "-".to_string() } else { lines.join("; ") });
    }
    println!("MEASURE {label}: the billing service read {gets} rows and wrote {puts} in {} calls", by_call.len());
    for call in calls(trace) {
        println!("MEASURE {label}: call {call}");
    }
    // BILLING IS PASSIVE: one event, to the payer, stored nowhere.
    assert_eq!(kinds.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), vec![0], "{label}: one UI event and nothing else");
    (own, own_bytes)
}

const ROUNDS: usize = 6;
const EACH: usize = 150;

fn timed() -> bool {
    std::env::var("VSERVER_MEASURE").is_ok()
}

fn setup(chain: &Chain) -> (TID, AccountNumber, AccountNumber) {
    let token = initial_setup(chain).unwrap();
    let (alice, bob) = (account!("alice"), account!("bob"));
    // The new holders, made while nobody is billed (the service that
    // makes an account has no fuel of its own).
    for i in 0..if timed() { 1 + ROUNDS * EACH } else { 1 } {
        chain.new_account(name(i)).unwrap();
        if i % 20 == 19 {
            chain.finish_block();
        }
    }
    enable_billing(chain, token).unwrap();
    buy_fuel(chain, token, PRODUCER_ACCOUNT, alice, 20_000_0000).get().unwrap();
    buy_fuel(chain, token, PRODUCER_ACCOUNT, bob, 20_000_0000).get().unwrap();
    // Past the first settlements, which take escrows and make rows.
    send(chain, token, alice, bob, 1).get().unwrap();
    send(chain, token, alice, bob, 1).get().unwrap();
    chain.finish_block();
    chain.take_events();
    (token, alice, bob)
}

#[psibase::test_case(packages("VirtualServer", "StagedTx"))]
fn what_billing_adds_to_a_plain_transfer(chain: Chain) -> Result<(), psibase::Error> {
    let (token, alice, bob) = setup(&chain);

    chain.start_block();
    let in_place = send(&chain, token, alice, bob, 1);
    describe("a transfer that changes rows in place", &chain, &in_place.trace);

    let fresh = name(0);
    chain.start_block();
    let creates = send(&chain, token, alice, fresh, 1);
    describe("a transfer that makes a new row", &chain, &creates.trace);
    chain.start_block();
    let again = send(&chain, token, alice, name(0), 1);
    describe("a second transfer to the same new holder", &chain, &again.trace);

    if !timed() {
        return Ok(());
    }
    // THE TIME, per transaction, over rounds: the least round is the
    // figure (what is above it is the machine's other work).
    let mut made = 1;
    let (mut new_rounds, mut place_rounds) = (Vec::new(), Vec::new());
    for _ in 0..ROUNDS {
        let fresh: Vec<AccountNumber> = (made..made + EACH).map(name).collect();
        made += EACH;
        chain.finish_block();
        let mut spent = std::time::Duration::ZERO;
        for (i, account) in fresh.iter().enumerate() {
            if i % 10 == 0 {
                chain.start_block();
            }
            let started = std::time::Instant::now();
            let sent = send(&chain, token, alice, *account, 1);
            spent += started.elapsed();
            assert!(sent.trace.error.is_none(), "{:?}", sent.trace.error_text());
        }
        new_rounds.push(spent.as_micros() as u64 / EACH as u64);
        let mut spent = std::time::Duration::ZERO;
        for i in 0..EACH {
            if i % 10 == 0 {
                chain.start_block();
            }
            let started = std::time::Instant::now();
            let sent = send(&chain, token, alice, bob, 1);
            spent += started.elapsed();
            assert!(sent.trace.error.is_none(), "{:?}", sent.trace.error_text());
        }
        place_rounds.push(spent.as_micros() as u64 / EACH as u64);
        chain.finish_block();
        chain.take_events();
    }
    println!(
        "MEASURE TIME us per transfer, {ROUNDS} rounds of {EACH}: a new row {new_rounds:?} (least {}); in place {place_rounds:?} (least {})",
        new_rounds.iter().min().unwrap(),
        place_rounds.iter().min().unwrap()
    );
    Ok(())
}
