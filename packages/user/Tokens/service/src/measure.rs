//! MEASUREMENTS, not tests of a rule: how long the history queries take
//! with a given number of stored transfers, and what a transfer, an
//! address row and a token's rows take in the node's databases. They are
//! printed as lines that begin `MEASURE`; what is asserted is that the
//! rows are there and the queries answer what was stored, so that a
//! measured query is one that works.
//!
//! IT ALWAYS RUNS, AND NEVER PASSES WITHOUT HAVING DONE ITS WORK:
//!
//! - AN ORDINARY RUN of the service's tests (`rs-test-Tokens`; the crate
//!   built without `TOKENS_MEASURE`) plays it at ONE SMALL SIZE,
//!   [`ORDINARY`] stored transfers: every row is read and every query
//!   must answer, the issuer's own history among them. Its `MEASURE`
//!   lines are of that size and are nobody's measurement.
//! - A MEASURING RUN is the crate built with the stored-transfer counts
//!   in the environment (the larger ones take minutes):
//!
//!   ```text
//!   TOKENS_MEASURE=100,10000 cargo-psibase test --manifest-path \
//!       packages/user/Tokens/service/Cargo.toml ... measure_
//!   ```
//!
//!   The variable is then held to its form: counts, each more than the
//!   one before, separated by commas. Anything else (empty, a word, a
//!   zero, a count out of order) FAILS the test and says why; nothing is
//!   skipped. (No query of history is refused for how much is stored: a
//!   page is read from the log's indexes and costs its rows.)

#![allow(non_snake_case)]

use crate::{Address, Wrapper};
use crate::{Proxies, Terms, TokenSettings, TransferFlags};
use psibase::services::token_types::{Precision, Quantity};
use psibase::*;
use std::time::Instant;
use tokens_core::{token_flag, State};

/// The stored transfers of an ordinary run: enough for a page of twenty
/// to be full with some left over, and seeded in under a second.
const ORDINARY: usize = 40;

/// What `TOKENS_MEASURE` asks for: the stored-transfer counts to measure
/// at. `Err`: why it is not that, in words.
fn asked_sizes(asked: &str) -> Result<Vec<usize>, String> {
    let mut sizes: Vec<usize> = Vec::new();
    for entry in asked.split(',') {
        let entry = entry.trim();
        let size: usize = entry.parse().map_err(|_| {
            format!("TOKENS_MEASURE={asked:?}: {entry:?} is not a count of stored transfers")
        })?;
        if size <= sizes.last().copied().unwrap_or(0) {
            return Err(format!(
                "TOKENS_MEASURE={asked:?}: each count is more than the one before it, and the first more than 0; {size} is not"
            ));
        }
        sizes.push(size);
    }
    Ok(sizes)
}

/// The stored-transfer counts this run plays, and whether it is a
/// measuring run: the counts asked for in the build's environment, or the
/// one small size of an ordinary run. A variable that is not counts fails
/// the test.
fn sizes() -> (Vec<usize>, bool) {
    match option_env!("TOKENS_MEASURE") {
        None => (vec![ORDINARY], false),
        Some(asked) => (
            asked_sizes(asked).unwrap_or_else(|why| panic!("{why}")),
            true,
        ),
    }
}

/// WHAT THE VARIABLE MAY SAY. (The faults: an entry that is no number
/// dropped and the rest measured, as it was; a variable with nothing
/// usable in it passing as "skipped".)
#[test]
fn the_sizes_asked_for_are_counts_in_rising_order_or_the_run_fails() {
    assert_eq!(asked_sizes("100"), Ok(vec![100]));
    assert_eq!(asked_sizes("100,10000"), Ok(vec![100, 10_000]));
    assert_eq!(asked_sizes(" 100 , 10000 "), Ok(vec![100, 10_000]));
    for bad in [
        "", " ", "yes", "100,", ",100", "100,many", "1e4", "-5", "100;200",
    ] {
        let why = asked_sizes(bad).expect_err(bad);
        assert!(
            why.contains("is not a count of stored transfers") && why.contains(&format!("{bad:?}")),
            "{bad:?}: {why}"
        );
    }
    for bad in ["0", "100,100", "10000,100", "100,0"] {
        let why = asked_sizes(bad).expect_err(bad);
        assert!(
            why.contains("more than the one before it"),
            "{bad:?}: {why}"
        );
    }
    // An ordinary run's one size fills a page of twenty with some over.
    assert!(ORDINARY > 20);
}

/// The databases a transfer can write to, by name.
const DATABASES: [(&str, DbId); 4] = [
    ("service", DbId::Service),
    ("writeOnly", DbId::WriteOnly),
    ("subjective", DbId::Subjective),
    ("blockLog", DbId::BlockLog),
];

fn usage(chain: &Chain) -> Vec<(u64, usize)> {
    DATABASES
        .iter()
        .map(|(_, db)| (chain.database_usage(*db), chain.database_rows(*db).len()))
        .collect()
}

fn push_together(chain: &Chain, actions: Vec<psibase::Action>) {
    let mut trx = Transaction {
        actions,
        ..Default::default()
    };
    chain.fill_tapos(&mut trx, 10);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: vec![],
        subjectiveData: None,
    });
    assert!(trace.error.is_none(), "{:?}", trace.error);
}

/// The median of `runs` timings of `ask`, in microseconds, and its last
/// answer.
fn timed(runs: usize, mut ask: impl FnMut() -> serde_json::Value) -> (u128, serde_json::Value) {
    let mut times = Vec::new();
    let mut last = serde_json::Value::Null;
    for _ in 0..runs {
        let started = Instant::now();
        last = ask();
        times.push(started.elapsed().as_micros());
    }
    times.sort();
    (times[times.len() / 2], last)
}

/// The rows of one of this service's tables in a database: (key bytes,
/// value bytes) of each. A stored key is the service (8 bytes), the
/// table's number (2), the index's number (1), then the key's members.
fn table_rows(chain: &Chain, db: DbId, table: u16, index: u8) -> Vec<(usize, usize)> {
    let mut prefix = Wrapper::SERVICE.value.to_be_bytes().to_vec();
    prefix.extend_from_slice(&table.to_be_bytes());
    prefix.push(index);
    chain
        .database_rows(db)
        .into_iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(key, value)| (key.len(), value))
        .collect()
}

#[psibase::test_case(packages("Tokens"))]
fn measure_history_queries_and_stored_bytes(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (sizes, measuring) = sizes();
    println!(
        "MEASURE run kind={} sizes={sizes:?}",
        if measuring { "measuring" } else { "ordinary" }
    );
    let alice = account!("alice");
    let bob = account!("bob");
    let dave = account!("dave");
    for account in [alice, bob, dave] {
        chain.new_account(account)?;
    }
    let a = Wrapper::push_from(&chain, alice);
    // A token whose issuer sees all, so that its whole history can be asked.
    let token = a
        .createWith(
            Precision::new(4).unwrap(),
            Quantity::new(u64::MAX / 2),
            TokenSettings(token_flag::ISSUER_SEES_ALL),
            Proxies::NONE,
        )
        .get()?;
    a.mint(token, Quantity::new(u64::MAX / 4), "".into())
        .get()?;
    // Bob lets the token land; dave has accepted it and is asked.
    Wrapper::push_from(&chain, bob).accept(token).get()?;
    Wrapper::push_from(&chain, bob)
        .setState(token, State::Accept as u8)
        .get()?;
    Wrapper::push_from(&chain, dave).accept(token).get()?;
    chain.finish_block();

    // THE ROWS, as stored.
    for (what, db, table) in [
        ("token record (TokenTable)", DbId::Service, 1u16),
        ("token totals (TotalsTable)", DbId::Service, 9),
        ("address row (AddressTable)", DbId::Service, 3),
    ] {
        let rows = table_rows(&chain, db, table, 0);
        let (key, value) = rows[0];
        assert!(
            rows.iter().all(|row| *row == (key, value)),
            "{what}: {rows:?}"
        );
        println!(
            "MEASURE row what=\"{what}\" key_bytes={key} value_bytes={value} total={} rows={}",
            key + value,
            rows.len()
        );
    }
    // THE NAME AND THE ICON, each a row of its own beside the record: the
    // issuer names the token and gives it an icon, and the rows are read
    // as stored (the name's row under its two keys).
    a.setName(token, crate::TokenName::from_exact("usd-savings").unwrap())
        .get()?;
    a.setIcon(
        token,
        crate::tests::store_file(&chain, alice, b"an icon, say").to_bytes(),
    )
    .get()?;
    chain.finish_block();
    for (what, table, index) in [
        ("token name (NameTable)", 10u16, 0u8),
        ("token name, second key (by issuer and name)", 10, 1),
        ("token icon (IconTable)", 2, 0),
    ] {
        let rows = table_rows(&chain, DbId::Service, table, index);
        let (key, value) = *rows.last().expect(what);
        println!(
            "MEASURE row what=\"{what}\" key_bytes={key} value_bytes={value} total={} rows={}",
            key + value,
            rows.len()
        );
    }

    let transfer_of = |to: AccountNumber, amount: u64, memo: &str| {
        Wrapper::pack_from(alice).transfer(
            token,
            Address::own(alice),
            Address::own(to),
            amount.into(),
            Memo::new(memo.into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    let transfer = |to: AccountNumber, memo: &str| transfer_of(to, 1, memo);

    // A TRANSFER THAT WAITS, with a memo, before everything else: its memo
    // is looked up across whatever history follows.
    let before = usage(&chain);
    push_together(
        &chain,
        vec![transfer(dave, "the memo of a waiting transfer")],
    );
    chain.finish_block();
    chain.finish_block();
    chain.finish_block();
    let after = usage(&chain);
    for (i, (name, _)) in DATABASES.iter().enumerate() {
        println!(
            "MEASURE waiting_transfer db={name} bytes={} rows={}",
            after[i].0 as i64 - before[i].0 as i64,
            after[i].1 as i64 - before[i].1 as i64
        );
    }
    for (what, db, table) in [
        ("waiting transfer's address row", DbId::Service, 3u16),
        (
            "by-trustee display index entry (ByTrusteeTable)",
            DbId::WriteOnly,
            5,
        ),
        // THE HISTORY LOG (`crate::history`): the waiting transfer's
        // entry (its memo is in it) and one index entry of each kind.
        (
            "log entry of a transfer with a 30-byte memo",
            DbId::Service,
            100,
        ),
        ("log index entry: an account's", DbId::Service, 101),
        (
            "log index entry: an account's, of one token",
            DbId::Service,
            102,
        ),
    ] {
        let rows = table_rows(&chain, db, table, 0);
        let (key, value) = *rows.last().unwrap();
        println!(
            "MEASURE row what=\"{what}\" key_bytes={key} value_bytes={value} total={} rows={}",
            key + value,
            rows.len()
        );
    }

    // (One session an account, made before anything is timed.)
    let sessions: Vec<(AccountNumber, String)> = [alice, bob, dave]
        .into_iter()
        .map(|user| (user, chain.login(user, Wrapper::SERVICE).unwrap()))
        .collect();
    let ask = |user: AccountNumber, query: &str| -> serde_json::Value {
        let login = &sessions
            .iter()
            .find(|(account, _)| *account == user)
            .unwrap()
            .1;
        let reply: serde_json::Value = chain.graphql_auth(Wrapper::SERVICE, query, login).unwrap();
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        reply["data"].clone()
    };
    let waiting = ask(
        dave,
        "query { mine(user: \"dave\") { edges { node { trustee kind tag } } } }",
    );
    let tag = waiting["mine"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| edge["node"]["kind"] == 1)
        .expect("the transfer waits")["node"]["tag"]
        .clone();
    // (A tag in an answer written as text: bare, or its digits in quotes.)
    let tag = match tag {
        serde_json::Value::String(digits) => digits,
        other => other.to_string(),
    };

    // PLAIN TRANSFERS, alice to bob, one unit each, 50 a transaction, 4
    // transactions a block.
    // (The first transfer of each transaction is of a different amount, so
    // that no two transactions are the same bytes; an amount is 8 bytes
    // whatever it is.)
    let mut stored = 0usize;
    let mut transactions = 0u64;
    for size in sizes {
        let before = usage(&chain);
        let started = Instant::now();
        let adding = size.saturating_sub(stored);
        let mut sent = 0;
        while sent < adding {
            let batch = (adding - sent).min(50);
            transactions += 1;
            push_together(
                &chain,
                (0..batch)
                    .map(|i| transfer_of(bob, if i == 0 { transactions } else { 1 }, ""))
                    .collect(),
            );
            sent += batch;
            if (sent / 50) % 4 == 0 {
                chain.finish_block();
            }
        }
        // (The history is the service's own rows: there the moment the
        // block is.)
        chain.finish_block();
        let seeding = started.elapsed();
        stored += adding;
        let after = usage(&chain);
        if adding > 0 {
            for (i, (name, _)) in DATABASES.iter().enumerate() {
                let bytes = after[i].0 as i64 - before[i].0 as i64;
                let rows = after[i].1 as i64 - before[i].1 as i64;
                // (In `service`: the log row and four index entries of each
                // transfer, 211 bytes in 5 rows, and whatever else the
                // chain's own services wrote for the transactions.)
                println!(
                    "MEASURE plain_transfers added={adding} db={name} bytes={bytes} rows={rows} bytes_per_transfer={:.1} rows_per_transfer={:.2}",
                    bytes as f64 / adding as f64,
                    rows as f64 / adding as f64
                );
            }
            println!(
                "MEASURE seeding stored={stored} added={adding} seconds={:.1}",
                seeding.as_secs_f64()
            );
        }

        const RUNS: usize = 7;
        let latest = format!(
            "query {{ history(user: \"bob\", last: 20) {{ edges {{ node {{ {} }} }} }} }}",
            crate::tests::MOVES
        );
        let (micros, answer) = timed(RUNS, || ask(bob, &latest));
        assert_eq!(
            answer["history"]["edges"].as_array().unwrap().len(),
            20.min(stored)
        );
        println!("MEASURE query what=\"latest 20 of an account\" stored={stored} median_micros={micros} runs={RUNS}");

        let latest_one = format!(
            "query {{ history(user: \"bob\", tokenId: {token}, last: 20) {{ edges {{ node {{ {} }} }} }} }}",
            crate::tests::MOVES
        );
        let (micros, answer) = timed(RUNS, || ask(bob, &latest_one));
        assert_eq!(
            answer["history"]["edges"].as_array().unwrap().len(),
            20.min(stored)
        );
        println!("MEASURE query what=\"latest 20 of an account in one token\" stored={stored} median_micros={micros} runs={RUNS}");

        // THE ISSUER'S LIST OF ITS TOKEN is kept from the moment the
        // issuer turns it on: turned on here, AFTER the stored bytes of
        // the plain transfers were read (a listed transfer is one more
        // index entry, 23 bytes), for twenty more transfers, and off
        // again.
        a.setHistory(token, true).get()?;
        let before = usage(&chain);
        transactions += 1;
        push_together(
            &chain,
            (0..20)
                .map(|i| transfer_of(bob, if i == 0 { transactions } else { 1 }, ""))
                .collect(),
        );
        chain.finish_block();
        stored += 20;
        let after = usage(&chain);
        println!(
            "MEASURE listed_transfers added=20 db=service bytes_per_transfer={:.1} rows_per_transfer={:.2}",
            (after[0].0 as i64 - before[0].0 as i64) as f64 / 20.0,
            (after[0].1 as i64 - before[0].1 as i64) as f64 / 20.0
        );
        let of_token = format!(
            "query {{ tokenHistory(user: \"alice\", tokenId: {token}, last: 20) {{ edges {{ node {{ {} }} }} }} }}",
            crate::tests::MOVES
        );
        let (micros, answer) = timed(RUNS, || ask(alice, &of_token));
        // (Whatever the size: a page costs its rows, and nothing is
        // refused for how much is stored.)
        assert_eq!(
            answer["tokenHistory"]["edges"].as_array().unwrap().len(),
            20
        );
        println!("MEASURE query what=\"latest 20 of one token (its issuer)\" stored={stored} median_micros={micros} runs={RUNS}");
        a.setHistory(token, false).get()?;

        let memo = format!("query {{ transfer(user: \"dave\", seq: \"{tag}\") {{ memo }} }}");
        let (micros, answer) = timed(RUNS, || ask(dave, &memo));
        assert_eq!(answer["transfer"]["memo"], "the memo of a waiting transfer");
        println!("MEASURE query what=\"a waiting transfer's memo\" stored={stored} median_micros={micros} runs={RUNS}");

        // What of that time is not the query: the door and one public
        // field.
        let (micros, _) = timed(RUNS, || ask(bob, "query { headBlock }"));
        println!("MEASURE query what=\"headBlock alone (the door)\" stored={stored} median_micros={micros} runs={RUNS}");
    }
    Ok(())
}
