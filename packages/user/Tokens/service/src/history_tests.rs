//! THE NUMBERS AND THE HISTORY LOG ON A CHAIN (gofractally/psibase#2582):
//! the numbers the node gives, the rows as they are stored, the 18
//! months, and what the query service answers of the log and to whom.
//! (The rules themselves are held natively: `tokens_core::log_tests`.)

#![allow(non_snake_case)]

use crate::tables::tables::*;
use crate::tests::{
    a_stand_in_bills, all_accept, digits, flat, pending_rows, push_together, LogRows, MOVES,
};
use crate::{Address, Kind, Seq, Tag, Terms, TokenSettings, TransferFlags, Wrapper};
use psibase::services::token_types::Precision;
use psibase::*;
use tokens_core::log::Entry;

const DAY_MICROS: i64 = 86_400_000_000;

fn memo(text: &str) -> Memo {
    Memo::new(text.into()).unwrap()
}

/// A token of `issuer` with these settings, accepted by every account of
/// the test, 10,000 minted.
fn token(chain: &Chain, issuer: AccountNumber, settings: TokenSettings) -> u32 {
    let w = Wrapper::push_from(chain, issuer);
    let token = w
        .createWith(
            Precision::new(0).unwrap(),
            1_000_000.into(),
            settings,
            crate::Proxies::NONE,
        )
        .get()
        .unwrap();
    all_accept(chain, token);
    w.mint(token, 10_000.into(), memo("")).get().unwrap();
    token
}

/// Deposits to `account`'s balance of `token` land from here on.
fn lands(chain: &Chain, account: AccountNumber, token: u32) {
    Wrapper::push_from(chain, account)
        .setState(token, 1)
        .get()
        .unwrap();
}

/// One transfer; its number.
fn pay(
    chain: &Chain,
    sender: AccountNumber,
    token: u32,
    from: Address,
    to: Address,
    amount: u64,
    text: &str,
) -> Seq {
    Wrapper::push_from(chain, sender)
        .transfer(
            token,
            from,
            to,
            amount.into(),
            memo(text),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .unwrap()
}

fn held(trustee: AccountNumber, beneficiary: AccountNumber, kind: u8, tag: u64) -> Address {
    Address {
        trustee,
        beneficiary,
        kind: Kind(kind),
        tag: Tag(tag),
    }
}

/// A query written as text, asked as `user` at the token service's host.
fn ask(chain: &Chain, user: AccountNumber, query: &str) -> serde_json::Value {
    // (A query is answered as of the head block: what the test pushed is
    // in a block of its own first.)
    chain.finish_block();
    let login = chain.login(user, Wrapper::SERVICE).unwrap();
    chain
        .graphql_auth(Wrapper::SERVICE, query, &login)
        .unwrap_or_else(|error| panic!("{query}: {error}"))
}

/// The answer's data, which must have no error.
fn answered(chain: &Chain, user: AccountNumber, query: &str) -> serde_json::Value {
    let reply = ask(chain, user, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

/// The words of the refusal of a query that must be refused.
fn refused(chain: &Chain, user: AccountNumber, query: &str) -> String {
    let reply = ask(chain, user, query);
    reply["errors"][0]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("{query} was answered: {reply}"))
        .to_string()
}

/// The numbers of a connection's edges, in the order answered.
fn numbers(connection: &serde_json::Value) -> Vec<u64> {
    connection["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| digits(&edge["node"]["seq"]).parse().unwrap())
        .collect()
}

/// Actions as one transaction, the `nth` of its kind in a block. (Two
/// transactions alike in everything are one transaction to the chain:
/// each is made another by a read of a token of another number, which
/// changes nothing and takes no number of the sequence.)
fn push_nth(chain: &Chain, mut actions: Vec<psibase::Action>, nth: u32) -> TransactionTrace {
    actions.push(Wrapper::pack_from(actions[0].sender).getToken(1_000_000 + nth));
    push_together(chain, actions)
}

fn accounts(chain: &Chain, names: &[&str]) -> Vec<AccountNumber> {
    names
        .iter()
        .map(|name| {
            let account = AccountNumber::from_exact(name).unwrap();
            chain.new_account(account).unwrap();
            account
        })
        .collect()
}

/// THE NUMBERS ARE THE CHAIN'S SEQUENCE: within a transaction each
/// transfer takes the next; a transaction that fails gives its numbers
/// back to the next transaction of the block; a new block's numbers have
/// its (later) time in their high half and start again.
#[psibase::test_case(packages("Tokens"))]
fn numbers_grow_within_a_transaction_across_transactions_of_a_block_and_across_blocks(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::NONE);
    lands(&chain, bob, token);
    let to_bob = |amount: u64| {
        Wrapper::pack_from(alice).transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            amount.into(),
            memo("n"),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    let entries =
        |chain: &Chain| -> Vec<u64> { LogRows::read(chain).entries.keys().copied().collect() };

    // ONE BLOCK, three transactions: two transfers; one that fails after
    // taking a number (more than alice has); one transfer.
    chain.start_block();
    chain.set_auto_block_start(false);
    let before = entries(&chain);
    let trace = push_together(&chain, vec![to_bob(1), to_bob(2)]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let trace = push_together(&chain, vec![to_bob(3), to_bob(1_000_000_000)]);
    assert!(trace.error.is_some(), "more than she has was sent");
    let trace = push_together(&chain, vec![to_bob(4)]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let block: Vec<u64> = entries(&chain)
        .into_iter()
        .filter(|seq| !before.contains(seq))
        .collect();
    // Three entries (the failed transaction left none), with three
    // numbers in a row: the failed one's two were given back.
    assert_eq!(block.len(), 3, "{block:?}");
    assert_eq!((block[1], block[2]), (block[0] + 1, block[0] + 2));
    let log = LogRows::read(&chain);
    let amounts: Vec<u64> = block
        .iter()
        .map(|seq| match &log.entries[seq] {
            Entry::Transfer { amount, .. } => *amount,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(amounts, [1, 2, 4]);

    // THE NEXT BLOCK: a later time in the high half, and the count from
    // where a block's count starts.
    chain.start_block();
    let trace = push_together(&chain, vec![to_bob(5)]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let next = *entries(&chain).last().unwrap();
    assert!(Seq(next).seconds() > Seq(block[0]).seconds());
    assert_eq!(next & 0xffff_ffff, block[0] & 0xffff_ffff);
    // (The time is the block's.)
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap();
    assert_eq!(Seq(next).seconds(), status.current.time.ticks());
    Ok(())
}

/// THE ROWS OF THE LOG ARE THESE BYTES. A transfer's row: its number as
/// the key (19 bytes with the table's prefix) and 76 bytes of value with
/// no memo and no data; one empty-valued index row of 27 bytes and one of
/// 31 for each party; 23 for the token's issuer where it keeps a history.
/// A change's value is 22 bytes, a sweep's 46. No value repeats its key.
#[psibase::test_case(packages("Tokens"))]
fn the_log_row_and_its_index_entries_are_these_bytes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::ISSUER_SEES_ALL);
    lands(&chain, bob, token);
    // (table, key bytes, value bytes) of the rows one number has.
    let rows_of = |seq: Seq| -> Vec<(u16, usize, usize)> {
        let mut rows: Vec<(u16, usize, usize)> = LogRows::read(&chain)
            .raw
            .iter()
            .filter(|(_, key, _)| key.ends_with(&seq.0.to_be_bytes()))
            .map(|(table, key, value)| (*table, key.len(), value.len()))
            .collect();
        rows.sort_unstable();
        rows
    };
    // A plain transfer between two own balances, no memo, no data: 5
    // rows, 211 bytes.
    let plain = pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        5,
        "",
    );
    assert_eq!(
        rows_of(plain),
        [
            (100, 19, 76),
            (101, 27, 0),
            (101, 27, 0),
            (102, 31, 0),
            (102, 31, 0)
        ]
    );
    let bytes: usize = rows_of(plain).iter().map(|(_, k, v)| k + v).sum();
    assert_eq!(bytes, 211);
    // The memo and the data are in the log row, byte for byte more.
    let data = psio::pjson::to_pjson(&7u32);
    let seq = Wrapper::push_from(&chain, alice)
        .transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            5.into(),
            memo("hello"),
            data.clone(),
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()?;
    assert_eq!(rows_of(seq)[0], (100, 19, 76 + 5 + data.len()));
    // With the issuer's history on: one more row, 23 bytes, no value.
    Wrapper::push_from(&chain, alice)
        .setHistory(token, true)
        .get()?;
    let listed = pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        5,
        "",
    );
    assert_eq!(
        rows_of(listed),
        [
            (100, 19, 76),
            (101, 27, 0),
            (101, 27, 0),
            (102, 31, 0),
            (102, 31, 0),
            (103, 23, 0)
        ]
    );
    // A change to the token: 22 bytes; a swept row that held funds: 46.
    let log = LogRows::read(&chain);
    let (changed, _) = log
        .entries
        .iter()
        .rev()
        .find(|(_, entry)| matches!(entry, Entry::Change { .. }))
        .unwrap();
    assert_eq!(rows_of(Seq(*changed))[0], (100, 19, 22));
    Wrapper::push_from(&chain, alice).cancel(token, 0).get()?;
    Wrapper::push_from(&chain, alice)
        .sweep(token, vec![Address::own(bob)], vec![], vec![], false)
        .get()?;
    let log = LogRows::read(&chain);
    let (swept, entry) = log.entries.iter().next_back().unwrap();
    assert!(
        matches!(entry, Entry::Swept { amount: 15, .. }),
        "{entry:?}"
    );
    assert_eq!(rows_of(Seq(*swept))[0], (100, 19, 46));
    Ok(())
}

/// AN ENTRY IS KEPT 18 MONTHS (548 days): until then nothing removes it;
/// from then the next entry removes the two oldest, and `cleanLog` up to
/// 64 a call, each with its index rows, answering how many.
#[psibase::test_case(packages("Tokens"))]
fn an_entry_older_than_18_months_is_removed_by_the_next_transfer_and_by_clean_log(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol] = accounts(&chain, &["alice", "bob", "carol"])[..] else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::NONE);
    lands(&chain, bob, token);
    for _ in 0..70 {
        pay(
            &chain,
            alice,
            token,
            Address::own(alice),
            Address::own(bob),
            1,
            "old",
        );
    }
    let clean = |n: u32| -> u32 { Wrapper::push_from(&chain, carol).cleanLog(n).get().unwrap() };
    let old: Vec<u64> = LogRows::read(&chain).entries.keys().copied().collect();
    assert!(old.len() > 70);
    // Nothing is expired: nothing is removed, by anyone, and nothing is
    // refused.
    assert_eq!(clean(64), 0);
    // One hour short of 548 days: still nothing.
    chain.start_block_after(MicroSeconds::from_ticks(548 * DAY_MICROS - 3_600_000_000));
    assert_eq!(clean(64), 0);
    pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        1,
        "new",
    );
    let kept: Vec<u64> = LogRows::read(&chain).entries.keys().copied().collect();
    assert_eq!(kept.len(), old.len() + 1);
    // Two hours on, every one of the old entries is 548 days old or more.
    // THE NEXT TRANSFER REMOVES THE TWO OLDEST, and no other.
    chain.start_block_after(MicroSeconds::from_ticks(2 * 3_600_000_000));
    pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        1,
        "new",
    );
    let after: Vec<u64> = LogRows::read(&chain).entries.keys().copied().collect();
    assert_eq!(after.len(), kept.len() + 1 - 2);
    assert_eq!(after[0], old[2], "the two oldest went");
    // `cleanLog`: none, one, and more than 64 asked for is 64.
    assert_eq!(clean(0), 0);
    assert_eq!(clean(1), 1);
    assert_eq!(clean(1_000), 64);
    let left = LogRows::read(&chain);
    assert_eq!(left.entries.len(), after.len() - 65);
    assert_eq!(left.entries.keys().next(), Some(&old[2 + 65]));
    // The rest of the expired ones, and never one of the two new ones.
    let expired = old.len() - 2 - 65;
    assert_eq!(clean(64) as usize, expired);
    assert_eq!(clean(64), 0);
    let left = LogRows::read(&chain);
    assert_eq!(left.entries.len(), 2);
    assert!(left
        .entries
        .values()
        .all(|entry| matches!(entry, Entry::Transfer { memo, .. } if memo == "new")));
    // EVERY INDEX ROW WENT WITH ITS ENTRY.
    assert_eq!(left.by_account.len(), 4);
    assert_eq!(left.by_account_token.len(), 4);
    assert!(left
        .by_account
        .iter()
        .all(|(_, seq)| left.entries.contains_key(seq)));
    assert!(left
        .by_account_token
        .iter()
        .all(|(_, _, seq)| left.entries.contains_key(seq)));
    // The balances are what they were: the log is not the ledger.
    assert_eq!(
        Wrapper::push_from(&chain, bob)
            .getBalance(token, bob)
            .get()?
            .value,
        72
    );
    Ok(())
}

/// `history.rs` IS THE ONLY WRITER OF THE LOG: no other file of the
/// service writes a row by a raw key, and no `#[table]` has one of the
/// log's four numbers.
#[test]
fn history_is_the_only_writer_of_the_log() {
    for (name, source) in [
        ("chain.rs", include_str!("chain.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("tables.rs", include_str!("tables.rs")),
    ] {
        for raw in ["kv_put", "kv_remove", "KvHandle::new", "kv_scan"] {
            assert!(!source.contains(raw), "{name} calls {raw}");
        }
    }
    let tables = include_str!("tables.rs");
    for number in crate::history::TABLES {
        assert!(
            !tables.contains(&format!("index = {number})"))
                && !tables.contains(&format!("index = {number},")),
            "a table is declared with the log's number {number}"
        );
    }
    assert_eq!(crate::history::TABLES, [100, 101, 102, 103, 104]);
}

/// EVERY PARTY OF A MOVE FINDS IT IN ITS HISTORY, IN ORDER: funds go from
/// what alice holds for bob to what carol holds for dave, twice; each of
/// the four accounts reads both, the newer first; a fifth reads neither.
#[psibase::test_case(packages("Tokens"))]
fn every_party_of_a_move_between_two_escrows_finds_it_in_its_history_in_order(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave, erin] =
        accounts(&chain, &["alice", "bob", "carol", "dave", "erin"])[..]
    else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::NONE);
    let (hers, theirs) = (held(alice, bob, 16, 0), held(carol, dave, 16, 0));
    // Carol takes deposits of this kind from anyone; alice opens hers.
    Wrapper::push_from(&chain, carol)
        .setOffer(token, Kind(16), Some(Terms(7)))
        .get()?;
    pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        hers,
        100,
        "set up",
    );
    let first = pay(&chain, alice, token, hers, theirs, 10, "one");
    let second = pay(&chain, alice, token, hers, theirs, 20, "two");
    assert!(second > first);
    let query = |user: AccountNumber| {
        format!("query {{ history(user: \"{user}\", tokenId: {token}, last: 2) {{ edges {{ cursor node {{ {MOVES} }} }} }} }}")
    };
    for party in [alice, bob, carol, dave] {
        let data = answered(&chain, party, &query(party));
        // AS ANSWERED: the newer first, and each cursor its entry's number.
        assert_eq!(numbers(&data["history"]), [second.0, first.0], "{party}");
        let cursors: Vec<String> = data["history"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| digits(&edge["cursor"]))
            .collect();
        assert_eq!(cursors, [second.0.to_string(), first.0.to_string()]);
        let data = flat(data);
        let node = &data["history"]["edges"][1]["node"];
        assert_eq!(
            (
                node["a"].as_str(),
                node["b"].as_str(),
                node["c"].as_str(),
                node["d"].as_str(),
                node["fromKind"].as_u64(),
                node["memo"].as_str()
            ),
            (
                Some("alice"),
                Some("bob"),
                Some("carol"),
                Some("dave"),
                Some(16),
                Some("two")
            ),
            "{party}: {node}"
        );
    }
    let none = answered(&chain, erin, &query(erin));
    assert!(numbers(&none["history"]).is_empty());
    Ok(())
}

/// A HISTORY OF ONE TOKEN IS ONLY THAT TOKEN'S, AND IT IS PAGED BY NUMBER:
/// a page ends before its `before`, exclusively, and a cursor is a number
/// (text that is none is refused).
#[psibase::test_case(packages("Tokens"))]
fn history_of_one_token_is_only_that_token_and_pages_by_number_newest_first(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    let (gold, silver) = (
        token(&chain, alice, TokenSettings::NONE),
        token(&chain, alice, TokenSettings::NONE),
    );
    lands(&chain, bob, gold);
    lands(&chain, bob, silver);
    let mut sent = Vec::new();
    for i in 0..5u64 {
        sent.push((
            gold,
            pay(
                &chain,
                alice,
                gold,
                Address::own(alice),
                Address::own(bob),
                1 + i,
                "g",
            ),
        ));
        sent.push((
            silver,
            pay(
                &chain,
                alice,
                silver,
                Address::own(alice),
                Address::own(bob),
                1 + i,
                "s",
            ),
        ));
    }
    let of = |token: u32| -> Vec<u64> {
        let mut seqs: Vec<u64> = sent
            .iter()
            .filter(|(t, _)| *t == token)
            .map(|(_, seq)| seq.0)
            .collect();
        seqs.reverse();
        seqs
    };
    let page = |args: &str| {
        answered(
            &chain,
            bob,
            &format!("query {{ history(user: \"bob\"{args}) {{ edges {{ node {{ seq transfer {{ tokenId }} }} }} pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor }} }} }}"),
        )["history"]
            .clone()
    };
    // One token's, all of them, newest first; bob's setState is no entry
    // of his (it is no movement and no change of the token).
    let golden = page(&format!(", tokenId: {gold}, last: 50"));
    assert_eq!(numbers(&golden), of(gold));
    assert_eq!(golden["pageInfo"]["hasPreviousPage"], false);
    // Pages of two: no entry twice, none left out.
    let first = page(&format!(", tokenId: {gold}, last: 2"));
    assert_eq!(numbers(&first), of(gold)[..2]);
    assert_eq!(first["pageInfo"]["hasPreviousPage"], true);
    let cursor = digits(&first["pageInfo"]["endCursor"]);
    assert_eq!(cursor, of(gold)[1].to_string());
    let second = page(&format!(", tokenId: {gold}, last: 2, before: \"{cursor}\""));
    assert_eq!(numbers(&second), of(gold)[2..4]);
    let cursor = digits(&second["pageInfo"]["endCursor"]);
    let third = page(&format!(", tokenId: {gold}, last: 2, before: \"{cursor}\""));
    assert_eq!(numbers(&third), of(gold)[4..]);
    assert_eq!(third["pageInfo"]["hasPreviousPage"], false);
    // Oldest first: `first` and `after`.
    let oldest = page(&format!(", tokenId: {gold}, first: 2"));
    let mut ascending = of(gold);
    ascending.reverse();
    assert_eq!(numbers(&oldest), ascending[..2]);
    assert_eq!(oldest["pageInfo"]["hasNextPage"], true);
    let cursor = digits(&oldest["pageInfo"]["endCursor"]);
    let more = page(&format!(
        ", tokenId: {gold}, first: 10, after: \"{cursor}\""
    ));
    assert_eq!(numbers(&more), ascending[2..]);
    assert_eq!(more["pageInfo"]["hasNextPage"], false);
    // Every token's: both, interleaved as they happened.
    let all = page(", last: 4");
    let newest: Vec<u64> = sent.iter().rev().take(4).map(|(_, seq)| seq.0).collect();
    assert_eq!(numbers(&all), newest);
    // A cursor is a number.
    for bad in [
        "query { history(user: \"bob\", last: 2, before: \"abc\") { edges { cursor } } }",
        "query { history(user: \"bob\", last: 2, before: \"-1\") { edges { cursor } } }",
        "query { history(user: \"bob\", first: 1, last: 1) { edges { cursor } } }",
    ] {
        let reply = ask(&chain, bob, bad);
        assert!(reply.get("errors").is_some(), "{bad}: {reply}");
    }
    Ok(())
}

/// `history` TAKES NO FILTER: an argument that names an address, or a
/// trustee to leave out, is no argument of the field and the query is
/// refused; and a page costs its rows: 100 asked for, 100 answered, the
/// newest, each one entry of the account's list.
#[psibase::test_case(packages("Tokens"))]
fn history_takes_no_filter(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::NONE);
    lands(&chain, bob, token);
    // (Each batch moves another amount: two transactions alike in
    // everything are one transaction to the chain.)
    let to_bob = |amount: u64| {
        Wrapper::pack_from(alice).transfer(
            token,
            Address::own(alice),
            Address::own(bob),
            amount.into(),
            memo(""),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
    };
    for batch in 1..=3 {
        let trace = push_together(&chain, (0..50).map(|_| to_bob(batch)).collect());
        assert!(trace.error.is_none(), "{:?}", trace.error);
    }
    let all: Vec<u64> = LogRows::read(&chain)
        .by_account_token
        .iter()
        .filter(|(account, t, _)| *account == alice.value && *t == token)
        .map(|(_, _, seq)| *seq)
        .collect();
    assert!(all.len() > 150);
    // A page is its rows: the newest 100 of her list, in order, and it
    // goes on from the last of them.
    let plain = answered(
        &chain,
        alice,
        &format!("query {{ history(user: \"alice\", tokenId: {token}, last: 100) {{ edges {{ node {{ seq }} }} pageInfo {{ hasPreviousPage endCursor }} }} }}"),
    );
    let newest: Vec<u64> = all.iter().rev().take(100).copied().collect();
    assert_eq!(numbers(&plain["history"]), newest);
    assert_eq!(plain["history"]["pageInfo"]["hasPreviousPage"], true);
    assert_eq!(
        digits(&plain["history"]["pageInfo"]["endCursor"]),
        newest[99].to_string()
    );
    // NO FILTER IS AN ARGUMENT OF THE FIELD: the query is refused, not
    // answered with something else.
    for filtered in [
        format!("query {{ history(user: \"alice\", tokenId: {token}, address: {{trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: \"0\"}}) {{ edges {{ cursor }} }} }}"),
        format!("query {{ history(user: \"alice\", tokenId: {token}, withoutTrustee: \"bob\", withoutKind: 16) {{ edges {{ cursor }} }} }}"),
        "query { history(user: \"alice\", withoutTrustee: \"bob\") { edges { cursor } } }".to_string(),
    ] {
        let reply = ask(&chain, alice, &filtered);
        assert!(reply.get("errors").is_some(), "{filtered}: {reply}");
        assert!(
            reply["data"]["history"].is_null(),
            "{filtered} was answered: {reply}"
        );
    }
    Ok(())
}

/// THE ISSUER READS ITS TOKEN'S WHOLE HISTORY ONLY WHILE IT KEEPS ONE, AND
/// ONLY FROM THE MOMENT IT TURNED IT ON: what happened before, and while
/// it was off, is not listed; nobody else reads it; a token that does not
/// let its issuer see all keeps none.
#[psibase::test_case(packages("Tokens"))]
fn the_issuer_reads_token_history_only_while_opted_in_and_only_from_then(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol] = accounts(&chain, &["alice", "bob", "carol"])[..] else {
        unreachable!()
    };
    let seen = token(&chain, alice, TokenSettings::ISSUER_SEES_ALL);
    let private = token(&chain, alice, TokenSettings::NONE);
    for account in [bob, carol] {
        lands(&chain, account, seen);
    }
    pay(
        &chain,
        alice,
        seen,
        Address::own(alice),
        Address::own(bob),
        50,
        "to bob",
    );
    let query = |user: AccountNumber, token: u32| {
        format!("query {{ tokenHistory(user: \"{user}\", tokenId: {token}, last: 50) {{ edges {{ node {{ seq transfer {{ memo }} change {{ whatName }} }} }} }} }}")
    };
    let read = |user: AccountNumber| -> Vec<String> {
        answered(&chain, user, &query(user, seen))["tokenHistory"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .map(|edge| {
                let node = &edge["node"];
                node["transfer"]["memo"]
                    .as_str()
                    .or(node["change"]["whatName"].as_str())
                    .unwrap()
                    .to_string()
            })
            .collect()
    };
    const OFF: &str = "this token keeps no history for its issuer";
    let before = pay(
        &chain,
        bob,
        seen,
        Address::own(bob),
        Address::own(carol),
        1,
        "before",
    );
    // Off: refused, though the issuer sees all.
    assert!(refused(&chain, alice, &query(alice, seen)).contains(OFF));
    // Only the issuer turns it on, and only on a token that sees all.
    let history = |who: AccountNumber, token: u32, on: bool| {
        Wrapper::push_from(&chain, who)
            .setHistory(token, on)
            .trace
            .error_text()
    };
    assert!(history(bob, seen, true).is_some_and(|e| e.contains("owner")));
    assert!(history(alice, private, true)
        .is_some_and(|e| e.contains("only a token created to let its issuer see all")));
    assert!(Wrapper::push_from(&chain, alice)
        .setTokenConf(seen, TokenSettings::KEEPS_HISTORY)
        .trace
        .error_text()
        .is_some_and(|e| e.contains("turned on and off with setHistory")));
    assert_eq!(history(alice, seen, true), None);
    assert_eq!(
        Wrapper::push_from(&chain, alice)
            .getToken(seen)
            .get()?
            .unwrap()
            .flags,
        TokenSettings(TokenSettings::ISSUER_SEES_ALL.0 | TokenSettings::KEEPS_HISTORY.0)
    );
    // On: from the change that turned it on; never the ones before.
    pay(
        &chain,
        bob,
        seen,
        Address::own(bob),
        Address::own(carol),
        1,
        "during",
    );
    assert_eq!(read(alice), ["historyOn", "during"]);
    let listed = LogRows::read(&chain);
    assert!(!listed.by_token.contains(&(seen, before.0)));
    // Nobody else, and not of a token that keeps it private.
    assert!(refused(&chain, bob, &query(bob, seen)).contains("read by its issuer"));
    assert!(refused(&chain, alice, &query(alice, private)).contains("read by its issuer"));
    // Off: refused again; what happens meanwhile is not listed. On again:
    // what was listed is read again, with the two changes.
    assert_eq!(history(alice, seen, false), None);
    assert!(refused(&chain, alice, &query(alice, seen)).contains(OFF));
    pay(
        &chain,
        bob,
        seen,
        Address::own(bob),
        Address::own(carol),
        1,
        "while off",
    );
    assert_eq!(history(alice, seen, true), None);
    pay(
        &chain,
        bob,
        seen,
        Address::own(bob),
        Address::own(carol),
        1,
        "again",
    );
    assert_eq!(
        read(alice),
        ["historyOn", "during", "historyOff", "historyOn", "again"]
    );
    Ok(())
}

/// A TRANSFER IS READ BY ITS NUMBER ONLY BY ITS PARTIES (and by the issuer
/// of a token that lets its issuer see all). A number is guessable: a
/// non-party is REFUSED, by the single form and by the list form, whole.
#[psibase::test_case(packages("Tokens"))]
fn a_non_party_is_refused_a_transfer_by_its_number_and_a_sees_all_issuer_is_not(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = accounts(&chain, &["alice", "bob", "carol", "dave"])[..] else {
        unreachable!()
    };
    let private = token(&chain, alice, TokenSettings::NONE);
    let seen = token(&chain, dave, TokenSettings::ISSUER_SEES_ALL);
    for token in [private, seen] {
        lands(&chain, bob, token);
        lands(&chain, alice, token);
    }
    pay(
        &chain,
        dave,
        seen,
        Address::own(dave),
        Address::own(alice),
        100,
        "",
    );
    let secret = pay(
        &chain,
        alice,
        private,
        Address::own(alice),
        Address::own(bob),
        5,
        "secret",
    );
    let watched = pay(
        &chain,
        alice,
        seen,
        Address::own(alice),
        Address::own(bob),
        5,
        "watched",
    );
    let one = |user: AccountNumber, seq: u64| {
        format!("query {{ transfer(user: \"{user}\", seq: \"{seq}\") {{ seq memo amount by from to time }} }}")
    };
    let list = |user: AccountNumber, seqs: &[u64]| {
        let seqs: Vec<String> = seqs.iter().map(|seq| format!("\"{seq}\"")).collect();
        format!(
            "query {{ transfers(user: \"{user}\", seqs: [{}]) {{ seq memo }} }}",
            seqs.join(", ")
        )
    };
    const WORDS: &str = "a transfer is read by the accounts of its two addresses";
    // Its two parties read it.
    for party in [alice, bob] {
        let data = answered(&chain, party, &one(party, secret.0));
        assert_eq!(data["transfer"]["memo"], "secret", "{party}");
        assert_eq!(digits(&data["transfer"]["seq"]), secret.0.to_string());
        assert_eq!(data["transfer"]["from"]["trustee"], "alice");
        assert_eq!(data["transfer"]["to"]["beneficiary"], "bob");
    }
    // Anybody else is refused, and told nothing of it: carol, and the
    // token's issuer where the token does not let it see all... (alice
    // is a party here; dave issues the other token and is nobody to this
    // one).
    for stranger in [carol, dave] {
        let reply = ask(&chain, stranger, &one(stranger, secret.0));
        assert!(
            reply["errors"][0]["message"]
                .as_str()
                .is_some_and(|m| m.contains(WORDS)),
            "{reply}"
        );
        assert!(!reply.to_string().contains("secret"), "{reply}");
        // The list form: one number that is not theirs refuses the whole.
        let reply = ask(&chain, stranger, &list(stranger, &[secret.0]));
        assert!(
            reply["errors"][0]["message"]
                .as_str()
                .is_some_and(|m| m.contains(WORDS)),
            "{reply}"
        );
    }
    // Carol with her own transfer beside it: still refused whole.
    lands(&chain, carol, private);
    let hers = pay(
        &chain,
        alice,
        private,
        Address::own(alice),
        Address::own(carol),
        1,
        "carol's",
    );
    assert!(refused(&chain, carol, &list(carol, &[hers.0, secret.0])).contains(WORDS));
    let data = answered(&chain, carol, &list(carol, &[hers.0]));
    assert_eq!(data["transfers"][0]["memo"], "carol's");
    // Naming a party as `user` from another's session is no way in.
    assert!(refused(&chain, carol, &one(alice, secret.0)).contains("must authorize"));
    // THE ISSUER OF A TOKEN THAT LETS IT SEE ALL reads a transfer of it
    // that it is no party of.
    let data = answered(&chain, dave, &one(dave, watched.0));
    assert_eq!(data["transfer"]["memo"], "watched");
    assert!(refused(&chain, carol, &one(carol, watched.0)).contains(WORDS));
    // No such number, and the number of an entry that is no transfer
    // (the token's creation): null, in place.
    let log = LogRows::read(&chain);
    let (created, _) = log
        .entries
        .iter()
        .find(|(_, entry)| matches!(entry, Entry::Change { token, .. } if *token == private))
        .unwrap();
    let data = answered(
        &chain,
        alice,
        &list(alice, &[secret.0, 12345, *created, hers.0]),
    );
    let memos: Vec<Option<&str>> = data["transfers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["memo"].as_str())
        .collect();
    assert_eq!(memos, [Some("secret"), None, None, Some("carol's")]);
    assert!(answered(&chain, alice, &one(alice, 12345))["transfer"].is_null());
    // More than 100 at a time is refused.
    let many: Vec<u64> = (1..=101).collect();
    assert!(refused(&chain, alice, &list(alice, &many)).contains("at most 100"));
    Ok(())
}

/// A WAITING ROW'S MEMO IS READ BY ITS TAG, AND NO OTHER KIND'S TAG IS A
/// TRANSFER'S NUMBER; and the entry that ends a waiting transfer names
/// the one that made it wait.
#[psibase::test_case(packages("Tokens"))]
fn a_waiting_rows_memo_is_read_by_its_tag_and_a_claim_names_the_transfer_that_waited(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, mallory] = accounts(&chain, &["alice", "bob", "mallory"])[..] else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::NONE);
    Wrapper::push_from(&chain, mallory).accept(token).get()?;
    lands(&chain, mallory, token);
    // To bob, who asks: it waits, at the address whose tag is its number.
    let sent = pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        30,
        "for you",
    );
    let waiting = pending_rows(&chain);
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].tag, sent.0);
    let rows = |user: AccountNumber, list: &str| -> Vec<serde_json::Value> {
        answered(
            &chain,
            user,
            &format!("query {{ {list}(user: \"{user}\", tokenId: {token}) {{ edges {{ node {{ kind tag amount transfer {{ seq memo by }} }} }} }} }}"),
        )[list]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| edge["node"].clone())
            .collect()
    };
    // Both of its accounts read what the sender said, with the row.
    for (user, list) in [(bob, "mine"), (alice, "heldByMe")] {
        let row = rows(user, list)
            .into_iter()
            .find(|row| row["kind"] == 1)
            .unwrap_or_else(|| panic!("{user} has no waiting row"));
        assert_eq!(
            (
                row["transfer"]["memo"].as_str(),
                row["transfer"]["by"].as_str(),
                digits(&row["transfer"]["seq"])
            ),
            (Some("for you"), Some("alice"), sent.0.to_string()),
            "{user}: {row}"
        );
    }
    // A row of any other kind has no transfer, whatever its tag: mallory
    // opens a pocket of her own under alice's number and reads nothing
    // of alice's.
    pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(mallory),
        5,
        "",
    );
    let pocket = held(mallory, mallory, 16, sent.0);
    pay(&chain, mallory, token, Address::own(mallory), pocket, 1, "");
    let hers = rows(mallory, "mine");
    assert_eq!(hers.len(), 2, "{hers:?}");
    for row in &hers {
        assert!(row["transfer"].is_null(), "{row}");
    }
    // Bob takes it: the entry that ends it names the one that sent it.
    let claimed = pay(
        &chain,
        bob,
        token,
        held(alice, bob, 1, sent.0),
        Address::own(bob),
        30,
        "thanks",
    );
    let data = answered(
        &chain,
        bob,
        &format!("query {{ history(user: \"bob\", tokenId: {token}, last: 5) {{ edges {{ node {{ seq transfer {{ memo waited {{ seq memo by amount }} }} }} }} }} }}"),
    );
    let edges = data["history"]["edges"].as_array().unwrap();
    assert_eq!(numbers(&data["history"]), [claimed.0, sent.0]);
    let (ended, made) = (&edges[0]["node"]["transfer"], &edges[1]["node"]["transfer"]);
    assert_eq!(ended["memo"], "thanks");
    assert_eq!(
        (
            ended["waited"]["memo"].as_str(),
            ended["waited"]["by"].as_str(),
            digits(&ended["waited"]["seq"]),
            digits(&ended["waited"]["amount"])
        ),
        (
            Some("for you"),
            Some("alice"),
            sent.0.to_string(),
            "30".to_string()
        )
    );
    // The one that sent it waited for nothing.
    assert!(made["waited"].is_null(), "{made}");
    Ok(())
}

/// A TOKEN'S DAYS ARE ROWS OF THEIR OWN: a day that closes is one row,
/// read by `tokenDays`; and they go when the token's record is swept.
#[psibase::test_case(packages("Tokens"))]
fn token_days_are_rows_read_by_token_days_and_removed_with_the_record(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    let token = token(&chain, alice, TokenSettings::NONE);
    lands(&chain, bob, token);
    let days = || -> Vec<(u16, u64, u64)> {
        chain
            .open::<_, DayTable>()
            .get_index_pk()
            .iter()
            .filter(|row| row.token == token)
            .map(|row| (row.day, row.transfers, row.issued))
            .collect()
    };
    let first = pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        5,
        "",
    );
    assert!(days().is_empty(), "no day has closed");
    // A day later, the next movement closes the day of the first.
    chain.start_block_after(MicroSeconds::from_ticks(DAY_MICROS));
    pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(bob),
        5,
        "",
    );
    let day = (first.seconds() / 86_400) as u16;
    assert_eq!(days(), [(day, 1, 10_000)]);
    let data = answered(
        &chain,
        bob,
        &format!("query {{ tokenDays(tokenId: {token}) {{ day transfers issued }} }}"),
    );
    let points = data["tokenDays"].as_array().unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(
        (
            points[0]["day"].as_u64(),
            points[0]["transfers"].as_u64(),
            digits(&points[0]["issued"])
        ),
        (Some(u64::from(day)), Some(1), "10000".to_string())
    );
    // The record swept: the token's day rows go with it.
    let a = Wrapper::push_from(&chain, alice);
    a.cancel(token, 0).get()?;
    a.sweep(
        token,
        vec![Address::own(alice), Address::own(bob)],
        vec![],
        vec![],
        false,
    )
    .get()?;
    a.sweep(token, vec![], vec![], vec![], true).get()?;
    assert!(days().is_empty());
    Ok(())
}

/// HOW MANY NUMBERS ONE BLOCK CAN BE MADE TO ISSUE, measured: a service
/// loops the cheapest transfer (one unit back and forth between two rows
/// of its own, no memo, no data) inside one action, action after action
/// in one block. This run is small and always the same (two actions of
/// 100): every looped transfer takes the next number of the block, and
/// the time of a looped transfer is printed. `TOKENS_CHURN=<per action>,
/// <actions>` runs it larger by hand, until something stops it (the
/// number reached, and what stopped it, are printed).
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_block_issues_a_number_for_each_looped_transfer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    let alice = accounts(&chain, &["alice"])[0];
    let hold = account!("ti-hold");
    let token = token(&chain, alice, TokenSettings::NONE);
    Wrapper::push_from(&chain, hold).accept(token).get()?;
    lands(&chain, hold, token);
    pay(
        &chain,
        alice,
        token,
        Address::own(alice),
        Address::own(hold),
        100,
        "",
    );
    // (Both rows exist before the measured loop.)
    pay(
        &chain,
        hold,
        token,
        Address::own(hold),
        held(hold, hold, 16, 0),
        50,
        "",
    );
    let (per_action, actions) = std::env::var("TOKENS_CHURN")
        .ok()
        .and_then(|text| {
            let (a, b) = text.split_once(',')?;
            Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
        })
        .unwrap_or((100, 2));
    let churn = psibase::Action {
        sender: alice,
        service: hold,
        method: MethodNumber::from("churn"),
        rawData: psio::to_pssz(&(token, per_action)).into(),
    };
    chain.start_block();
    chain.set_auto_block_start(false);
    let before = LogRows::read(&chain).entries.len();
    let started = std::time::Instant::now();
    let mut done = 0u32;
    let mut stopped = String::new();
    for nth in 0..actions {
        let trace = push_nth(&chain, vec![churn.clone()], nth);
        if let Some(error) = trace.error {
            stopped = error.to_string();
            break;
        }
        done += per_action;
    }
    let elapsed = started.elapsed();
    let log = LogRows::read(&chain);
    let made: Vec<u64> = log.entries.keys().copied().skip(before).collect();
    println!(
        "MEASURE churn per_action={per_action} actions={actions} transfers={done} numbers={} seconds={:.3} micros_per_transfer={:.1} stopped={stopped:?}",
        made.len(),
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1e6 / f64::from(done.max(1)),
    );
    // ONE NUMBER FOR EACH LOOPED TRANSFER, in a row, all of one block.
    assert_eq!(made.len() as u32, done);
    if made.is_empty() {
        // (A run by hand that asked for more than one action may do.)
        return Ok(());
    }
    assert!(made.windows(2).all(|pair| pair[1] == pair[0] + 1));
    assert_eq!(Seq(made[0]).seconds(), Seq(*made.last().unwrap()).seconds());
    if std::env::var("TOKENS_CHURN").is_err() {
        assert_eq!(done, 200, "{stopped}");
    }
    Ok(())
}

/// ANY SERVICE CAN TAKE NUMBERS IN A TIGHT LOOP: a service that calls the
/// chain's sequence and nothing else, `n` times an action. A transfer
/// later in the same block takes the next number after all of them: the
/// count is the block's, whoever took it. This run is small (two actions
/// of 1,000). `TOKENS_SPIN=<per action>,<actions>` runs it larger by
/// hand: the calls made in one block, the time of a call and what
/// stopped it are printed, and then a transfer is tried in that block
/// and its outcome printed (at the block's cap of 2^24 - 1 numbers the
/// node refuses the call, and the transfer's transaction with it).
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_transfer_takes_the_number_after_whatever_else_took_numbers_in_its_block(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    let [alice, bob] = accounts(&chain, &["alice", "bob"])[..] else {
        unreachable!()
    };
    let hold = account!("ti-hold");
    let token = token(&chain, alice, TokenSettings::NONE);
    lands(&chain, bob, token);
    let by_hand = std::env::var("TOKENS_SPIN").ok().and_then(|text| {
        let (a, b) = text.split_once(',')?;
        Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
    });
    let (per_action, actions) = by_hand.unwrap_or((1_000, 2));
    let spin = psibase::Action {
        sender: alice,
        service: hold,
        method: MethodNumber::from("spin"),
        rawData: psio::to_pssz(&(per_action,)).into(),
    };
    let to_bob = Wrapper::pack_from(alice).transfer(
        token,
        Address::own(alice),
        Address::own(bob),
        1.into(),
        memo(""),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    );
    chain.start_block();
    chain.set_auto_block_start(false);
    // (Where the block's count stands before the loop: one transfer.)
    let trace = push_together(&chain, vec![to_bob.clone()]);
    assert!(trace.error.is_none(), "{:?}", trace.error);
    let first = *LogRows::read(&chain).entries.keys().last().unwrap();
    let started = std::time::Instant::now();
    let (mut calls, mut stopped) = (0u64, String::new());
    for nth in 0..actions {
        let trace = push_nth(&chain, vec![spin.clone()], nth);
        if let Some(error) = trace.error {
            stopped = error.to_string();
            break;
        }
        calls += u64::from(per_action);
    }
    let elapsed = started.elapsed();
    println!(
        "MEASURE spin per_action={per_action} actions={actions} calls={calls} seconds={:.3} nanos_per_call={:.1} stopped={stopped:?}",
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1e9 / calls.max(1) as f64,
    );
    let trace = push_nth(&chain, vec![to_bob], 100_000);
    println!("MEASURE spin then_a_transfer error={:?}", trace.error);
    if by_hand.is_none() {
        // THE TRANSFER'S NUMBER FOLLOWS THE 2,000 THE OTHER SERVICE TOOK.
        assert!(trace.error.is_none(), "{:?}", trace.error);
        let next = *LogRows::read(&chain).entries.keys().last().unwrap();
        assert_eq!(next, first + 2_000 + 1);
    }
    Ok(())
}

/// THE CHAIN OF A PAIR ON A CHAIN (`Terms::LINKS`, 8): a trustee whose
/// rows are linked reads its transfers with one account newest first,
/// from the pair's head and then record by record; what a linked leg
/// stores and is billed is measured against the 316 billed bytes of a
/// transfer that is not linked, which do not move; and a head goes with
/// the last record of its chain.
#[psibase::test_case(packages("Tokens", "TestIssuers"))]
fn a_linked_rows_transfers_are_read_by_counterparty_newest_first_and_cost_this(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let [alice, bob, carol] = accounts(&chain, &["alice", "bob", "carol"])[..] else {
        unreachable!()
    };
    let hold = account!("ti-hold");
    let (gold, silver) = (
        token(&chain, alice, TokenSettings::NONE),
        token(&chain, alice, TokenSettings::NONE),
    );
    // `ti-hold` offers rows of kind 16 that anyone deposits into, kept at
    // zero, WITH ITS TRANSFERS LINKED BY COUNTERPARTY (8).
    let linked = Terms(1 | 2 | 4 | 8 | 32);
    for token in [gold, silver] {
        Wrapper::push_from(&chain, hold).accept(token).get()?;
        Wrapper::push_from(&chain, hold)
            .setOffer(token, Kind(16), Some(linked))
            .get()?;
        for account in [bob, carol] {
            lands(&chain, account, token);
            pay(
                &chain,
                alice,
                token,
                Address::own(alice),
                Address::own(account),
                500,
                "",
            );
        }
    }
    // Only a service that bills is told what a transaction stored.
    a_stand_in_bills(&chain);
    let billed = |result: ChainResult<Seq>| -> (Seq, i64) {
        let seq = result.get().unwrap();
        let stored = result.trace.storage_settled().expect("settled").user;
        (
            seq,
            stored.objectiveAdded as i64 - stored.objectiveRemoved as i64,
        )
    };
    let send = |sender: AccountNumber, token: u32, from: Address, to: Address, text: &str| {
        billed(Wrapper::push_from(&chain, sender).transfer(
            token,
            from,
            to,
            1.into(),
            memo(text),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        ))
    };
    // The rows of one number in the log's tables: (table, key, value).
    let rows_of = |seq: Seq| -> Vec<(u16, usize, usize)> {
        let mut rows: Vec<(u16, usize, usize)> = LogRows::read(&chain)
            .raw
            .iter()
            .filter(|(table, key, _)| *table != 104 && key.ends_with(&seq.0.to_be_bytes()))
            .map(|(table, key, value)| (*table, key.len(), value.len()))
            .collect();
        rows.sort_unstable();
        rows
    };
    let heads = || LogRows::read(&chain).heads;
    let pair = |x: AccountNumber, y: AccountNumber| tokens_core::log::pair(x.value, y.value);
    let bobs = held(hold, bob, 16, 0);

    // NOT LINKED: 316 billed bytes, no head, as ever.
    let (plain, plain_billed) = send(bob, gold, Address::own(bob), Address::own(carol), "");
    assert_eq!(plain_billed, 316);
    assert_eq!(rows_of(plain)[0], (100, 19, 76));
    assert!(heads().is_empty());

    // Bob deposits with `ti-hold`: the row opens, and the pair's chain
    // begins. Then again: the pair's head is there.
    let (d1, _) = send(bob, gold, Address::own(bob), bobs, "d1");
    assert_eq!(heads().get(&pair(bob, hold)), Some(&d1.0));
    let (d2, one_link) = send(bob, gold, Address::own(bob), bobs, "");
    // Carol deposits into bob's row: `ti-hold` with bob (a pair that is
    // there) and with carol (A NEW PAIR: one head row more). Then again:
    // both pairs are there.
    let (c1, two_links_one_new) = send(carol, gold, Address::own(carol), bobs, "");
    let (c2, two_links) = send(carol, gold, Address::own(carol), bobs, "");
    // One of another token, on the same chain.
    let (s1, _) = send(bob, silver, Address::own(bob), bobs, "silver");
    assert_eq!(
        heads(),
        [(pair(bob, hold), s1.0), (pair(carol, hold), c2.0)]
            .into_iter()
            .collect()
    );
    // WHAT A LINK COSTS, measured. The head row: a key of 27 bytes and
    // the 8 bytes of a number.
    let head_rows: Vec<(usize, usize)> = LogRows::read(&chain)
        .raw
        .iter()
        .filter(|(table, _, _)| *table == 104)
        .map(|(_, key, value)| (key.len(), value.len()))
        .collect();
    assert_eq!(head_rows, [(27, 8), (27, 8)]);
    let (log_one, log_two) = (rows_of(d2)[0].2, rows_of(c2)[0].2);
    println!(
        "MEASURE link unlinked_log_row=76 unlinked_billed={plain_billed} one_link_log_row={log_one} one_link_existing_pair_billed={one_link} two_links_log_row={log_two} two_links_existing_pairs_billed={two_links} two_links_one_new_pair_billed={two_links_one_new} new_pair_adds={}",
        two_links_one_new - two_links
    );
    // (The node's curve: cost(n) = n + min(136, 12 + n*n/256) for a row
    // of n bytes of key and value.)
    let cost = |n: usize| (n + (12 + n * n / 256).min(136)) as i64;
    // An existing pair: only the log row is larger (the head is rewritten
    // in place); the index rows are those of two accounts, as unlinked.
    assert_eq!(one_link - plain_billed, cost(19 + log_one) - cost(19 + 76));
    // A new pair: the head row besides.
    assert_eq!(two_links_one_new - two_links, cost(27 + 8));
    // (Carol's deposit names three accounts: one more pair of index rows.)
    assert_eq!(
        two_links - plain_billed,
        cost(19 + log_two) - cost(19 + 76) + cost(27) + cost(31)
    );

    // THE CHAIN, READ BY THE TRUSTEE'S OWN QUERY SERVICE: newest first.
    let door = |more: &str| -> serde_json::Value {
        let reply = chain
            .get(hold, &format!("/transfers?trustee=ti-hold{more}"))
            .unwrap();
        assert_eq!(
            reply.status,
            200,
            "{}",
            String::from_utf8_lossy(&reply.body)
        );
        serde_json::from_slice(&reply.body).unwrap()
    };
    let seqs = |page: &serde_json::Value| -> Vec<u64> {
        page["transfers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["seq"].as_str().unwrap().parse().unwrap())
            .collect()
    };
    let with_bob = door("&counterparty=bob&limit=100");
    assert_eq!(seqs(&with_bob), [s1.0, c2.0, c1.0, d2.0, d1.0]);
    assert_eq!(with_bob["more"], false);
    assert_eq!(with_bob["last"].as_str(), Some(d1.0.to_string().as_str()));
    // With carol: her two, and none of bob's own.
    assert_eq!(seqs(&door("&counterparty=carol&limit=100")), [c2.0, c1.0]);
    // A page of two, and the next from where it stopped.
    let first = door("&counterparty=bob&limit=2");
    assert_eq!(seqs(&first), [s1.0, c2.0]);
    assert_eq!(first["more"], true);
    let last = first["last"].as_str().unwrap();
    assert_eq!(last, c2.0.to_string());
    let rest = door(&format!("&counterparty=bob&limit=100&before={last}"));
    assert_eq!(seqs(&rest), [c1.0, d2.0, d1.0]);
    // One token of the chain: the other token's record is walked and
    // left out.
    assert_eq!(
        seqs(&door(&format!("&counterparty=bob&token={gold}&limit=100"))),
        [c2.0, c1.0, d2.0, d1.0]
    );
    assert_eq!(
        seqs(&door(&format!(
            "&counterparty=bob&token={silver}&limit=100"
        ))),
        [s1.0]
    );
    // An account `ti-hold` has no chain with (alice only ever paid own
    // balances): an empty page, nothing refused.
    let none = door("&counterparty=alice&limit=100");
    assert!(seqs(&none).is_empty());
    assert_eq!(
        (none["more"].as_bool(), none["last"].as_str()),
        (Some(false), Some("0"))
    );
    // THE SAME CHAIN SERVES THE OTHER ACCOUNT OF THE PAIR; and nobody
    // reads another party's.
    let his = r_tokens::Wrapper::push_from(&chain, bob)
        .transfersIn(bob, None, Some(hold), Seq::NONE, 100)
        .get()?;
    assert_eq!(
        his.transfers.iter().map(|t| t.seq).collect::<Vec<_>>(),
        [s1, c2, c1, d2, d1]
    );
    let refused = r_tokens::Wrapper::push_from(&chain, bob)
        .transfersIn(hold, None, Some(bob), Seq::NONE, 100)
        .get();
    assert!(format!("{:#}", refused.unwrap_err())
        .contains("read by the party and its own sub-accounts"));

    // 548 DAYS ON, the log is cleaned: the heads go with the records they
    // point at, and the chain is empty.
    chain.start_block_after(MicroSeconds::from_ticks(549 * DAY_MICROS));
    while Wrapper::push_from(&chain, carol).cleanLog(64).get()? != 0 {}
    assert!(heads().is_empty(), "{:?}", heads());
    assert!(seqs(&door("&counterparty=bob&limit=100")).is_empty());
    Ok(())
}
