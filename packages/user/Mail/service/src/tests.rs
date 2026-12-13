//! The service and its queries on a test chain: every permission, every
//! bound, expiry, and whose transaction the freed storage is counted in.

#![cfg(test)]

use crate::limits::*;
use crate::tables::*;
use crate::Wrapper;
use psibase::*;

const MAIL: AccountNumber = account!("mail");
const DAY: u32 = 24 * 60 * 60;

fn why<T>(result: Result<T, anyhow::Error>) -> String {
    result.err().map(|error| error.to_string()).unwrap_or_default()
}

fn people(chain: &Chain) -> Result<[AccountNumber; 4], psibase::Error> {
    let all = [account!("alice"), account!("bob"), account!("carol"), account!("dave")];
    for account in all {
        chain.new_account(account)?;
    }
    Ok(all)
}

fn cid(body: &[u8]) -> Vec<u8> {
    sha256(body).to_vec()
}

fn send(chain: &Chain, from: AccountNumber, to: &[AccountNumber], ttl: u32, body: &[u8]) -> Result<u64, anyhow::Error> {
    Wrapper::push_from(chain, from).send(to.to_vec(), String::new(), cid(body), ttl, body.to_vec()).get()
}

fn pass(chain: &Chain, seconds: i64) {
    chain.start_block_after(MicroSeconds::from_ticks(seconds * 1_000_000));
}

fn now(chain: &Chain) -> u32 {
    let status = chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap();
    (status.current.time.ticks() / 1_000_000) as u32
}

fn head(chain: &Chain, id: u64) -> Option<MailHead> {
    chain.open::<MailHead, MailTable>().get_index_pk().get(&id)
}

fn mail_ids(chain: &Chain) -> Vec<u64> {
    chain.open::<MailHead, MailTable>().get_index_pk().iter().map(|row| row.id).collect()
}

fn body_ids(chain: &Chain) -> Vec<u64> {
    chain.open::<MailBody, BodyTable>().get_index_pk().iter().map(|row| row.id).collect()
}

fn inbox_rows(chain: &Chain) -> Vec<(AccountNumber, u64)> {
    chain.open::<Inbox, InboxTable>().get_index_pk().iter().map(|row| (row.to, row.id)).collect()
}

fn knock_rows(chain: &Chain) -> Vec<(AccountNumber, AccountNumber)> {
    chain.open::<Knock, KnockTable>().get_index_pk().iter().map(|row| (row.to, row.from)).collect()
}

// The queries, as pql (the only form the service takes).

fn door(chain: &Chain, login: &str, via: bool, post: psio::graphql::Post) -> Result<Vec<u8>, String> {
    let mut headers = Vec::new();
    if !login.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {login}")));
    }
    if via {
        headers.push(HttpHeader::new("X-Psibase-Via", "another"));
    }
    let (method, target, body) = match post {
        psio::graphql::Post::Schema => ("GET", "/pql-schema", Vec::new()),
        psio::graphql::Post::Query(body) => ("POST", "/pql", body.to_vec()),
    };
    let content = if method == "POST" { "application/octet-stream" } else { "" };
    let reply = chain
        .http(&HttpRequest { host: format!("{MAIL}.psibase.io"), method: method.into(), target: target.into(), contentType: content.into(), body: body.into(), headers })
        .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!("status {}: {}", reply.status, String::from_utf8_lossy(&reply.body)));
    }
    Ok(reply.body.to_vec())
}

fn ask_through(chain: &Chain, user: Option<AccountNumber>, via: bool, query: &str) -> serde_json::Value {
    let login = user.map(|user| chain.login(user, MAIL).unwrap()).unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(query, &psio::graphql::Variables::new(), Some(&handlers), |post| door(chain, &login, via, post))
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
}

fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    ask_through(chain, user, false, query)
}

fn number(value: &serde_json::Value) -> u64 {
    value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse().ok())).unwrap_or_else(|| panic!("not a number: {value}"))
}

/// The ids of `user`'s inbox as `asker` is answered them, or the refusal.
fn inbox_as(chain: &Chain, asker: Option<AccountNumber>, user: AccountNumber) -> Result<Vec<u64>, String> {
    let reply = ask(chain, asker, &format!("query {{ inbox(user: \"{user}\") {{ edges {{ node {{ id from provider cid size sent expires }} }} pageInfo {{ hasNextPage }} }} }}"));
    if let Some(errors) = reply.get("errors") {
        return Err(errors[0]["message"].as_str().unwrap_or("").to_string());
    }
    Ok(reply["data"]["inbox"]["edges"].as_array().unwrap().iter().map(|edge| number(&edge["node"]["id"])).collect())
}

fn body_as(chain: &Chain, asker: Option<AccountNumber>, user: AccountNumber, id: u64) -> Result<Option<String>, String> {
    let reply = ask(chain, asker, &format!("query {{ body(user: \"{user}\", id: {id}) }}"));
    if let Some(errors) = reply.get("errors") {
        return Err(errors[0]["message"].as_str().unwrap_or("").to_string());
    }
    Ok(reply["data"]["body"].as_str().map(str::to_string))
}

const DENIED: &str = "permission denied";

#[psibase::test_case(packages("Mail"))]
fn the_bounds_are_those_the_client_is_built_to(_chain: Chain) -> Result<(), psibase::Error> {
    assert_eq!(MAX_BODY, mail_core::wire::MAX_MAILBOX);
    assert_eq!(MAX_RECIPIENTS, mail_core::wire::MAX_RECIPIENTS);
    assert_eq!(MAIL.to_string(), mail_core::SERVICE);
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn a_message_is_a_pointer_for_each_reader_and_one_body(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, _dave] = people(&chain)?;
    let sealed = b"sealed bytes, opaque to the chain";
    let id = Wrapper::push_from(&chain, alice).send(vec![bob, carol], "https://provider.example".into(), cid(sealed), 7 * DAY, sealed.to_vec()).get()?;
    assert_eq!(id, 1);
    let row = head(&chain, id).unwrap();
    assert_eq!((row.from, row.to.clone(), row.size as usize, row.provider.as_str(), row.cid.clone()), (alice, vec![bob, carol], sealed.len(), "https://provider.example", cid(sealed)));
    assert_eq!(row.expires - row.sent, 7 * DAY);
    assert_eq!(inbox_rows(&chain), [(bob, 1), (carol, 1)]);
    assert_eq!(body_ids(&chain), [1]);
    // No time given: 30 days.
    let second = send(&chain, bob, &[alice], 0, b"x")?;
    assert_eq!(second, 2);
    let row = head(&chain, second).unwrap();
    assert_eq!(row.expires - row.sent, DEFAULT_TTL);
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn send_refuses_what_is_out_of_bounds_and_stores_nothing(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, _carol, _dave] = people(&chain)?;
    let push = |to: Vec<AccountNumber>, provider: &str, content: Vec<u8>, ttl: u32, body: &[u8]| why(Wrapper::push_from(&chain, alice).send(to, provider.into(), content, ttl, body.to_vec()).get());
    assert!(push(vec![], "", cid(b"x"), 0, b"x").contains("1 to 32 readers"));
    let crowd: Vec<AccountNumber> = (0..33).map(|n| format!("r{}{}", (b'a' + n / 26) as char, (b'a' + n % 26) as char).parse().unwrap()).collect();
    assert!(push(crowd, "", cid(b"x"), 0, b"x").contains("1 to 32 readers"));
    assert!(push(vec![bob, bob], "", cid(b"x"), 0, b"x").contains("named once"));
    assert!(push(vec![bob], "", cid(b""), 0, b"").contains("1 to 65536 bytes"));
    let big = vec![7u8; MAX_BODY + 1];
    assert!(push(vec![bob], "", cid(&big), 0, &big).contains("1 to 65536 bytes"));
    assert!(push(vec![bob], "", cid(b"y"), 0, b"x").contains("content id"));
    assert!(push(vec![bob], "", vec![1; 31], 0, b"x").contains("content id"));
    assert!(push(vec![bob], "", cid(b"x"), MIN_TTL - 1, b"x").contains("an hour to a year"));
    assert!(push(vec![bob], "", cid(b"x"), MAX_TTL + 1, b"x").contains("an hour to a year"));
    assert!(push(vec![account!("nobody")], "", cid(b"x"), 0, b"x").contains("no account"));
    assert!(push(vec![bob], "has a space", cid(b"x"), 0, b"x").contains("provider"));
    assert!(push(vec![bob], &"p".repeat(MAX_PROVIDER + 1), cid(b"x"), 0, b"x").contains("provider"));
    assert!(mail_ids(&chain).is_empty() && body_ids(&chain).is_empty() && inbox_rows(&chain).is_empty());
    // The largest body, the shortest and the longest time are taken.
    let full = vec![7u8; MAX_BODY];
    assert_eq!(push(vec![bob], "", cid(&full), MIN_TTL, &full), "");
    assert_eq!(push(vec![bob], "", cid(b"x"), MAX_TTL, b"x"), "");
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn a_pointer_and_a_body_are_answered_only_to_whom_they_belong(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = people(&chain)?;
    let id = send(&chain, alice, &[bob, carol], 0, b"for bob and carol")?;
    chain.finish_block();

    // The inbox: its own account only. Not another account, not nobody, not another app's page.
    assert_eq!(inbox_as(&chain, Some(bob), bob).unwrap(), [id]);
    assert_eq!(inbox_as(&chain, Some(carol), carol).unwrap(), [id]);
    assert_eq!(inbox_as(&chain, Some(alice), alice).unwrap(), Vec::<u64>::new(), "the sender has no pointer");
    assert!(inbox_as(&chain, Some(dave), bob).unwrap_err().contains(DENIED));
    assert!(inbox_as(&chain, None, bob).unwrap_err().contains(DENIED));
    // The header by which the node marks a request another app's page made through it cannot be written by a
    // client: it changes nothing either way.
    let via = ask_through(&chain, Some(bob), true, &format!("query {{ inbox(user: \"{bob}\") {{ edges {{ node {{ id }} }} }} }}"));
    assert_eq!(number(&via["data"]["inbox"]["edges"][0]["node"]["id"]), id);
    assert!(ask_through(&chain, None, true, &format!("query {{ inbox(user: \"{bob}\") {{ edges {{ node {{ id }} }} }} }}"))["errors"][0]["message"].as_str().unwrap().contains(DENIED));

    // The body: a reader that holds its pointer, and the sender. Anybody else: nothing, in the same words as for no message.
    let hex = psio::hex::to_hex_lower(b"for bob and carol");
    assert_eq!(body_as(&chain, Some(bob), bob, id).unwrap(), Some(hex.clone()));
    assert_eq!(body_as(&chain, Some(alice), alice, id).unwrap(), Some(hex.clone()));
    assert_eq!(body_as(&chain, Some(dave), dave, id).unwrap(), None);
    assert_eq!(body_as(&chain, Some(dave), dave, 999).unwrap(), None);
    assert!(body_as(&chain, Some(dave), bob, id).unwrap_err().contains(DENIED));
    assert!(body_as(&chain, None, bob, id).unwrap_err().contains(DENIED));

    // A reader that took its copy holds no pointer any more: it is not answered the body again.
    Wrapper::push_from(&chain, bob).take(vec![id]).get()?;
    chain.finish_block();
    assert_eq!(body_as(&chain, Some(bob), bob, id).unwrap(), None);
    assert_eq!(body_as(&chain, Some(carol), carol, id).unwrap(), Some(hex));

    // Whether an account exists is public.
    let reply = ask(&chain, None, "query { accountsOf(accounts: [\"alice\", \"nobody\"]) { account exists } }");
    assert_eq!(reply["data"]["accountsOf"], serde_json::json!([{ "account": "alice", "exists": true }, { "account": "nobody", "exists": false }]));
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn take_removes_the_readers_pointer_and_the_message_with_the_last(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = people(&chain)?;
    let id = send(&chain, alice, &[bob, carol], 0, b"two readers")?;
    let take = |who: AccountNumber, ids: Vec<u64>| why(Wrapper::push_from(&chain, who).take(ids).get().map_err(anyhow::Error::from));
    assert!(take(dave, vec![id]).contains("not addressed to you"));
    assert!(take(alice, vec![id]).contains("not addressed to you"), "the sender is no reader");
    assert!(take(bob, vec![999]).contains("no such message"));
    assert!(take(bob, vec![]).contains("1 to 64"));
    assert!(take(bob, (0..65).collect()).contains("1 to 64"));
    assert_eq!(inbox_rows(&chain), [(bob, id), (carol, id)], "a refused take changes nothing");

    assert_eq!(take(bob, vec![id]), "");
    assert_eq!((head(&chain, id).unwrap().to, inbox_rows(&chain), body_ids(&chain)), (vec![carol], vec![(carol, id)], vec![id]));
    assert!(take(bob, vec![id]).contains("not addressed to you"), "taken once");
    assert_eq!(take(carol, vec![id]), "");
    assert!(mail_ids(&chain).is_empty() && body_ids(&chain).is_empty() && inbox_rows(&chain).is_empty());
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn only_the_sender_recalls(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, _dave] = people(&chain)?;
    let id = send(&chain, alice, &[bob, carol], 0, b"sent in haste")?;
    assert!(why(Wrapper::push_from(&chain, bob).recall(id).get().map_err(anyhow::Error::from)).contains("not your message"));
    assert!(why(Wrapper::push_from(&chain, alice).recall(99).get().map_err(anyhow::Error::from)).contains("no such message"));
    Wrapper::push_from(&chain, alice).recall(id).get()?;
    assert!(mail_ids(&chain).is_empty() && body_ids(&chain).is_empty() && inbox_rows(&chain).is_empty());
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn an_expired_message_is_gone_to_every_query_and_each_send_clears_two_the_oldest_first(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = people(&chain)?;
    // Five messages that expire at different times, not in the order sent.
    let hour = MIN_TTL;
    let a = send(&chain, alice, &[bob], 5 * hour, b"expires fifth")?;
    let b = send(&chain, bob, &[carol], hour, b"expires first")?;
    let c = send(&chain, carol, &[bob, dave], 3 * hour, b"expires third")?;
    let d = send(&chain, alice, &[bob], 2 * hour, b"expires second")?;
    let e = send(&chain, dave, &[bob], 4 * hour, b"expires fourth")?;
    chain.finish_block();
    assert_eq!(inbox_as(&chain, Some(bob), bob).unwrap(), [a, c, d, e]);

    // Three have passed: no query returns them, though their rows are still there.
    pass(&chain, 3 * hour as i64 + 60);
    chain.finish_block();
    assert_eq!(mail_ids(&chain), [a, b, c, d, e]);
    assert_eq!(inbox_as(&chain, Some(bob), bob).unwrap(), [a, e]);
    assert_eq!(body_as(&chain, Some(bob), bob, c).unwrap(), None);
    assert_eq!(body_as(&chain, Some(carol), carol, c).unwrap(), None, "not to its sender either");
    assert!(body_as(&chain, Some(bob), bob, a).unwrap().is_some());

    // A send, by somebody who sent none of them, removes the two that expired first: b, then d.
    let f = send(&chain, dave, &[alice], 0, b"a new one")?;
    assert_eq!(mail_ids(&chain), [a, c, e, f]);
    assert_eq!(body_ids(&chain), [a, c, e, f]);
    assert_eq!(inbox_rows(&chain), [(alice, f), (bob, a), (bob, c), (bob, e), (dave, c)]);
    // The next send removes the one left (c, with both its pointers), and nothing that has not expired.
    let g = send(&chain, dave, &[alice], 0, b"another")?;
    assert_eq!(mail_ids(&chain), [a, e, f, g]);
    assert_eq!(inbox_rows(&chain), [(alice, f), (alice, g), (bob, a), (bob, e)]);
    let h = send(&chain, dave, &[alice], 0, b"and another")?;
    assert_eq!(mail_ids(&chain), [a, e, f, g, h], "nothing was due");

    // sweep: anybody, up to n, oldest first; nothing that has not expired.
    pass(&chain, 2 * hour as i64);
    assert!(why(Wrapper::push_from(&chain, carol).sweep(0).get().map_err(anyhow::Error::from)).contains("1 to 32"));
    assert!(why(Wrapper::push_from(&chain, carol).sweep(33).get().map_err(anyhow::Error::from)).contains("1 to 32"));
    Wrapper::push_from(&chain, carol).sweep(1).get()?;
    assert_eq!(mail_ids(&chain), [a, f, g, h], "e expired before a");
    Wrapper::push_from(&chain, carol).sweep(32).get()?;
    assert_eq!(mail_ids(&chain), [f, g, h]);
    // An expired message cannot be taken into a later one's place: taking it is still its reader's to do.
    assert_eq!(now(&chain) > head(&chain, f).unwrap().sent, true);
    Ok(())
}

/// The bytes a transaction's trace says it added and removed (the node
/// counts them and `vserver.finishTx` settles them against the payer).
fn settled(trace: &TransactionTrace) -> (i64, i64) {
    let settled = trace.storage_settled().expect("the transaction was settled");
    (settled.user.objectiveAdded as i64, settled.user.objectiveRemoved as i64)
}

#[psibase::test_case(packages("Mail", "VirtualServer"))]
fn freed_storage_is_counted_in_the_transaction_of_whoever_removes_it(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = people(&chain)?;
    let body = vec![9u8; 4000];
    // Alice stores two messages: her transactions are counted the bytes added.
    let first = Wrapper::push_from(&chain, alice).send(vec![bob], String::new(), cid(&body), MIN_TTL, body.clone());
    let (added, removed) = settled(&first.trace);
    assert!(added > 4000 && removed == 0, "the sender pays for the body, the head and the pointer: {added} {removed}");
    let second = Wrapper::push_from(&chain, alice).send(vec![bob, carol], String::new(), cid(&body), MIN_TTL, body.clone());
    let (added_two, _) = settled(&second.trace);
    assert!(added_two > added, "one more pointer");
    println!("STORAGE one message of 4000 bytes to one reader: {added} bytes; to two readers: {added_two} bytes");

    // Both expire. DAVE sends: his transaction removes them first, and the freed bytes are counted in HIS
    // transaction (the network credits the account whose transaction removes rows; `vserver`, "Free").
    pass(&chain, MIN_TTL as i64 + 60);
    let small = b"dave's own".to_vec();
    let clearing = Wrapper::push_from(&chain, dave).send(vec![alice], String::new(), cid(&small), MIN_TTL, small.clone());
    assert!(clearing.trace.error.is_none(), "{:?}", clearing.trace.error);
    let (dave_added, dave_removed) = settled(&clearing.trace);
    // (The counter row was rewritten in place by each: it is in neither.)
    assert!(dave_removed >= added + added_two - 64, "what alice's two messages took is freed in dave's transaction: {dave_removed} of {added}+{added_two}");
    assert!(dave_added < 400, "and he is counted only his own small message: {dave_added}");
    println!("STORAGE a send that clears 2 expired messages: +{dave_added} -{dave_removed} bytes in the sender's transaction");
    assert_eq!(mail_ids(&chain), [3]);

    // A reader that takes the last pointer frees the message: counted in the reader's transaction.
    let taking = Wrapper::push_from(&chain, alice).take(vec![3]);
    let (take_added, take_removed) = settled(&taking.trace);
    assert!(take_added == 0 && take_removed > 0, "{take_added} {take_removed}");
    println!("STORAGE take of the last pointer: -{take_removed} bytes in the reader's transaction");
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn a_knock_is_one_contentless_row_a_pair_seen_only_by_the_two(chain: Chain) -> Result<(), psibase::Error> {
    let [alice, bob, carol, dave] = people(&chain)?;
    let refused = |result: Result<(), psibase::Error>| why(result.map_err(anyhow::Error::from));
    assert!(refused(Wrapper::push_from(&chain, alice).knock(alice).get()).contains("their own door"));
    assert!(refused(Wrapper::push_from(&chain, alice).knock(account!("nobody")).get()).contains("no such account"));
    Wrapper::push_from(&chain, alice).knock(bob).get()?;
    Wrapper::push_from(&chain, alice).knock(bob).get()?;
    Wrapper::push_from(&chain, carol).knock(bob).get()?;
    Wrapper::push_from(&chain, alice).knock(dave).get()?;
    assert_eq!(knock_rows(&chain), [(bob, alice), (bob, carol), (dave, alice)], "knocking twice is one knock");
    chain.finish_block();

    let knocks = |asker: Option<AccountNumber>, field: &str, user: AccountNumber| {
        let reply = ask(&chain, asker, &format!("query {{ {field}(user: \"{user}\") {{ from to at }} }}"));
        match reply.get("errors") {
            Some(errors) => Err(errors[0]["message"].as_str().unwrap_or("").to_string()),
            None => Ok(reply["data"][field].as_array().unwrap().iter().map(|k| format!("{}>{}", k["from"].as_str().unwrap(), k["to"].as_str().unwrap())).collect::<Vec<_>>()),
        }
    };
    assert_eq!(knocks(Some(bob), "knocks", bob).unwrap(), ["alice>bob", "carol>bob"]);
    assert_eq!(knocks(Some(alice), "knocked", alice).unwrap(), ["alice>bob", "alice>dave"]);
    assert!(knocks(Some(carol), "knocks", bob).unwrap_err().contains(DENIED));
    assert!(knocks(None, "knocks", bob).unwrap_err().contains(DENIED));
    assert!(knocks(Some(bob), "knocked", alice).unwrap_err().contains(DENIED));

    // Answered by the one knocked at; taken back by the knocker; nobody else's.
    Wrapper::push_from(&chain, dave).answer(vec![carol]).get()?;
    assert_eq!(knock_rows(&chain).len(), 3, "dave answers only knocks at his own door");
    Wrapper::push_from(&chain, bob).answer(vec![alice]).get()?;
    assert_eq!(knock_rows(&chain), [(bob, carol), (dave, alice)]);
    Wrapper::push_from(&chain, alice).unknock(dave).get()?;
    assert_eq!(knock_rows(&chain), [(bob, carol)]);
    assert!(refused(Wrapper::push_from(&chain, bob).answer(vec![]).get()).contains("1 to 32"));

    // Swept by anybody, only when 30 days old; and gone to the queries by then.
    Wrapper::push_from(&chain, dave).sweepKnocks(vec![(bob, carol)]).get()?;
    assert_eq!(knock_rows(&chain), [(bob, carol)]);
    pass(&chain, KNOCK_TTL as i64 + 60);
    chain.finish_block();
    assert_eq!(knocks(Some(bob), "knocks", bob).unwrap(), Vec::<String>::new());
    Wrapper::push_from(&chain, dave).sweepKnocks(vec![(bob, carol), (alice, bob)]).get()?;
    assert!(knock_rows(&chain).is_empty());
    Ok(())
}
