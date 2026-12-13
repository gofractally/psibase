//! The service and its queries on a test chain.

#![cfg(test)]

use crate::events::{self, Event};
use crate::limits::*;
use crate::tables::*;
use crate::Wrapper;
use event_wire::Audience;
use psibase::*;
use std::collections::BTreeMap;

const CHAT: AccountNumber = account!("chat");
const NOT_YOURS: &str = "not addressed to you";
const NO_MAIL: &str = "no such mail";

type Outcome = Result<(), psibase::Error>;

/// Why a call was refused; empty if it was not.
fn why<T>(result: Result<T, anyhow::Error>) -> String {
    result.err().map(|error| error.to_string()).unwrap_or_default()
}

/// A key of the right form (no point of the curve: the chain does not look).
fn key(n: u8) -> Vec<u8> {
    let mut key = vec![n; KEY_LEN];
    key[0] = 2 + n % 2;
    key
}

/// THE ONE PLACE an account is given what it needs to chat (today: its
/// chat keys). Every test that needs an account that can chat comes here,
/// through `people` and `crowd` or by itself.
fn can_chat(chain: &Chain, account: AccountNumber, n: u8) -> Result<(), psibase::Error> {
    Wrapper::push_from(chain, account).setKeys(0, key(n), key(10 + n)).get()?;
    Ok(())
}

/// alice, bob and carol have chat keys; mallory has an account and none.
fn people(chain: &Chain) -> Result<[AccountNumber; 4], psibase::Error> {
    let all = [account!("alice"), account!("bob"), account!("carol"), account!("mallory")];
    for (n, account) in all.iter().enumerate() {
        chain.new_account(*account)?;
        if n < 3 {
            can_chat(chain, *account, n as u8)?;
        }
    }
    Ok(all)
}

/// `count` more accounts with chat keys.
fn crowd(chain: &Chain, count: usize) -> Result<Vec<AccountNumber>, psibase::Error> {
    let mut all = Vec::new();
    for n in 0..count {
        let name = format!("r{}{}", (b'a' + (n / 26) as u8) as char, (b'a' + (n % 26) as u8) as char);
        let account = name.parse::<AccountNumber>().unwrap();
        chain.new_account(account)?;
        can_chat(chain, account, 1)?;
        all.push(account);
    }
    Ok(all)
}

fn send(chain: &Chain, from: AccountNumber, to: &[AccountNumber], ttl: u32, body: &[u8]) -> Result<u64, anyhow::Error> {
    Wrapper::push_from(chain, from).send(to.to_vec(), ttl, body.to_vec()).get()
}

/// Lets `seconds` pass: the next action runs in a block that much later.
fn pass(chain: &Chain, seconds: i64) {
    chain.start_block_after(MicroSeconds::from_ticks(seconds * 1_000_000));
}

/// The time an action pushed now is given, in seconds.
fn now(chain: &Chain) -> u32 {
    let status = chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap();
    (status.current.time.ticks() / 1_000_000) as u32
}

/// The service's live events since this was last called, in order, each
/// with who may read it. Finishes the block.
fn told(chain: &Chain) -> Vec<(Audience, Event)> {
    chain.finish_block();
    chain
        .take_events()
        .iter()
        .filter(|emitted| emitted.service == CHAT)
        .map(|emitted| {
            assert_eq!(emitted.kind, 0, "a live event, never a stored one");
            let (audience, body) = event_wire::unpack(&emitted.event).unwrap();
            let (service, index, data) = event_wire::unpack_body(body).unwrap();
            assert_eq!(service, CHAT.value);
            (audience, Event::unpack(index, data).unwrap())
        })
        .collect()
}

fn readers(accounts: &[AccountNumber]) -> Audience {
    Audience::Accounts(accounts.iter().map(|account| account.value).collect())
}

// What is in the tables.

fn head(chain: &Chain, id: u64) -> Option<MailHead> {
    chain.open::<MailHead, MailTable>().get_index_pk().get(&id)
}

fn body(chain: &Chain, id: u64) -> Option<Vec<u8>> {
    chain.open::<MailBody, BodyTable>().get_index_pk().get(&id).map(|row| row.body)
}

fn mail_ids(chain: &Chain) -> Vec<u64> {
    chain.open::<MailHead, MailTable>().get_index_pk().iter().map(|row| row.id).collect()
}

fn body_ids(chain: &Chain) -> Vec<u64> {
    chain.open::<MailBody, BodyTable>().get_index_pk().iter().map(|row| row.id).collect()
}

/// The ids in the order they expire.
fn expiry_order(chain: &Chain) -> Vec<u64> {
    let rows: Vec<MailHead> = chain.open::<MailHead, MailTable>().get_index::<(u32, u64)>(1).iter().collect();
    assert!(rows.windows(2).all(|pair| (pair[0].expires, pair[0].id) < (pair[1].expires, pair[1].id)));
    rows.iter().map(|row| row.id).collect()
}

fn inbox_rows(chain: &Chain) -> Vec<(AccountNumber, u64)> {
    chain.open::<Inbox, InboxTable>().get_index_pk().iter().map(|row| (row.to, row.id)).collect()
}

fn keys(chain: &Chain, account: AccountNumber) -> Option<Keys> {
    chain.open::<Keys, KeysTable>().get_index_pk().get(&account)
}

// The queries.

/// One request of the query service's pql doors, with `login` (empty: as
/// nobody): the reply's bytes. `via`: with the header by which the node
/// marks a request another app's page made through it, written by the client.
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
        .http(&HttpRequest { host: format!("{CHAT}.psibase.io"), method: method.into(), target: target.into(), contentType: content.into(), body: body.into(), headers })
        .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!("status {}: {}", reply.status, String::from_utf8_lossy(&reply.body)));
    }
    Ok(reply.body.to_vec())
}

/// A query as `user` (nobody, for `None`); the whole reply. It is sent as
/// pql, the only form the service takes: psio's client fetches the schema
/// the service publishes, compiles the text against it, posts the compiled
/// query to `/pql` and writes the pssz answer out as a GraphQL response.
fn ask_through(chain: &Chain, user: Option<AccountNumber>, via: bool, query: &str) -> serde_json::Value {
    let login = user.map(|user| chain.login(user, CHAT).unwrap()).unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(query, &psio::graphql::Variables::new(), Some(&handlers), |post| door(chain, &login, via, post))
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
}

fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    ask_through(chain, user, false, query)
}

/// The reply's data, which must have come without an error.
fn answer(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    let reply = ask(chain, user, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

/// A 64-bit number of an answer: a number, or text where a number of JSON
/// would not hold it.
fn number(value: &serde_json::Value) -> u64 {
    value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse().ok())).unwrap_or_else(|| panic!("not a number: {value}"))
}

/// A mail as a reader holds it: what the inbox query returns for it, and
/// what the events are applied to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    from: String,
    sent: u32,
    expires: u32,
    size: u32,
    /// As hex.
    body: String,
}

const MAIL_FIELDS: &str = "id from sent expires size body";

fn held(node: &serde_json::Value) -> (u64, Held) {
    let field = |name: &str| number(&node[name]) as u32;
    (number(&node["id"]), Held { from: node["from"].as_str().unwrap().to_string(), sent: field("sent"), expires: field("expires"), size: field("size"), body: node["body"].as_str().unwrap().to_string() })
}

/// One page of `user`'s inbox, asked by `user`: its ids, and its page info.
fn inbox_page(chain: &Chain, user: AccountNumber, args: &str) -> (Vec<(u64, Held)>, serde_json::Value) {
    let query = format!("query {{ inbox(user: \"{user}\"{args}) {{ edges {{ cursor node {{ {MAIL_FIELDS} }} }} pageInfo {{ hasNextPage hasPreviousPage startCursor endCursor }} }} }}");
    let page = answer(chain, Some(user), &query)["inbox"].clone();
    let rows = page["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            let row = held(&edge["node"]);
            assert_eq!(edge["cursor"], format!("{:016x}", row.0), "a cursor is the mail's id");
            row
        })
        .collect();
    (rows, page["pageInfo"].clone())
}

/// The whole of `user`'s inbox, a page at a time, and the block time it
/// was read at.
fn inbox(chain: &Chain, user: AccountNumber) -> (BTreeMap<u64, Held>, u32) {
    let time = number(&answer(chain, Some(user), "query { time }")["time"]) as u32;
    let mut all = BTreeMap::new();
    let mut after = String::new();
    for _ in 0..100 {
        let (rows, info) = inbox_page(chain, user, &format!(", first: 50{after}"));
        all.extend(rows);
        if info["hasNextPage"] != true {
            return (all, time);
        }
        after = format!(", after: \"{}\"", info["endCursor"].as_str().unwrap());
    }
    panic!("an inbox without an end");
}

fn inbox_ids(chain: &Chain, user: AccountNumber) -> Vec<u64> {
    inbox(chain, user).0.into_keys().collect()
}

fn mail(chain: &Chain, user: AccountNumber, id: u64) -> Option<(u64, Held)> {
    let data = answer(chain, Some(user), &format!("query {{ mail(user: \"{user}\", id: {id}) {{ {MAIL_FIELDS} }} }}"));
    (!data["mail"].is_null()).then(|| held(&data["mail"]))
}

// ------------------------------------------------------------------ setKeys

#[psibase::test_case(packages("Chat"))]
fn first_keys_are_version_1_and_each_change_is_the_next(chain: psibase::Chain) -> Outcome {
    let dave = account!("dave");
    chain.new_account(dave)?;
    assert_eq!(keys(&chain, dave), None);
    // No row yet: only "from none" is taken.
    for wrong in [1, 2, u32::MAX] {
        assert!(why(Wrapper::push_from(&chain, dave).setKeys(wrong, key(1), key(2)).get()).contains("the keys are not at the version expected"));
    }
    assert_eq!(keys(&chain, dave), None);
    let at = now(&chain);
    Wrapper::push_from(&chain, dave).setKeys(0, key(1), key(2)).get()?;
    assert_eq!(keys(&chain, dave), Some(Keys { account: dave, version: 1, enc_key: key(1), sign_key: key(2), set_at: at }));

    // A change names the version it replaces; anything else is refused and changes nothing.
    for wrong in [0, 2, 7] {
        assert!(why(Wrapper::push_from(&chain, dave).setKeys(wrong, key(3), key(4)).get()).contains("the keys are not at the version expected"));
    }
    assert_eq!(keys(&chain, dave).unwrap().version, 1);
    Wrapper::push_from(&chain, dave).setKeys(1, key(3), key(4)).get()?;
    Wrapper::push_from(&chain, dave).setKeys(2, key(5), key(6)).get()?;
    let row = keys(&chain, dave).unwrap();
    assert_eq!((row.version, row.enc_key, row.sign_key), (3, key(5), key(6)));
    // The row is the sender's own: nobody else's changed.
    let erin = account!("erin");
    chain.new_account(erin)?;
    Wrapper::push_from(&chain, erin).setKeys(0, key(7), key(8)).get()?;
    assert_eq!(keys(&chain, dave).unwrap().version, 3);
    assert_eq!(keys(&chain, erin).unwrap().version, 1);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_key_is_33_bytes_that_start_with_2_or_3(chain: psibase::Chain) -> Outcome {
    let dave = account!("dave");
    chain.new_account(dave)?;
    let mut uncompressed = key(1);
    uncompressed[0] = 4;
    let mut zero = key(1);
    zero[0] = 0;
    for bad in [Vec::new(), vec![2; 32], vec![2; 34], vec![3; 65], uncompressed, zero] {
        for (enc, sign) in [(bad.clone(), key(2)), (key(1), bad.clone())] {
            assert!(why(Wrapper::push_from(&chain, dave).setKeys(0, enc, sign).get()).contains("a key is 33 bytes, the first 2 or 3"), "{bad:?}");
        }
    }
    assert_eq!(keys(&chain, dave), None);
    // Both forms of a compressed point are taken.
    let (even, odd) = (key(0), key(1));
    assert_eq!((even[0], odd[0]), (2, 3));
    Wrapper::push_from(&chain, dave).setKeys(0, even, odd).get()?;
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_key_change_is_told_to_everybody_with_the_whole_row(chain: psibase::Chain) -> Outcome {
    let dave = account!("dave");
    chain.new_account(dave)?;
    told(&chain);
    Wrapper::push_from(&chain, dave).setKeys(0, key(1), key(2)).get()?;
    Wrapper::push_from(&chain, dave).setKeys(1, key(3), key(4)).get()?;
    // A refused change tells nothing.
    assert!(Wrapper::push_from(&chain, dave).setKeys(1, key(5), key(6)).get().is_err());
    assert_eq!(
        told(&chain),
        vec![
            (Audience::Public, Event::KeysChanged(events::KeysChanged { account: dave.value, version: 1, enc_key: key(1), sign_key: key(2) })),
            (Audience::Public, Event::KeysChanged(events::KeysChanged { account: dave.value, version: 2, enc_key: key(3), sign_key: key(4) })),
        ]
    );
    Ok(())
}

// --------------------------------------------------------------------- send

#[psibase::test_case(packages("Chat"))]
fn a_mail_is_stored_for_its_recipients_and_told_to_exactly_them(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    told(&chain);
    let at = now(&chain);
    assert_eq!(send(&chain, alice, &[bob, carol], 3600, b"sealed one")?, 1);
    // To oneself is a mail like any other.
    assert_eq!(send(&chain, alice, &[alice], 0, b"sealed two")?, 2);
    assert_eq!(send(&chain, bob, &[alice], 60, b"sealed three")?, 3);

    assert_eq!(head(&chain, 1), Some(MailHead { id: 1, from: alice, sent: at, expires: at + 3600, size: 10, to: vec![bob, carol] }));
    assert_eq!(body(&chain, 1).as_deref(), Some(&b"sealed one"[..]));
    assert_eq!(head(&chain, 2).unwrap().to, vec![alice]);
    assert_eq!((mail_ids(&chain), body_ids(&chain)), (vec![1, 2, 3], vec![1, 2, 3]));
    assert_eq!(inbox_rows(&chain), vec![(alice, 2), (alice, 3), (bob, 1), (carol, 1)]);
    assert_eq!(expiry_order(&chain), vec![3, 1, 2]);

    // Each is told as it was stored (the test chain gives every transaction a block of its own, a second apart).
    let event = |id, from: AccountNumber, ttl, body: &[u8]| {
        let sent = head(&chain, id).unwrap().sent;
        assert_eq!(sent, at + id as u32 - 1);
        Event::Mail(events::Mail { id, from: from.value, sent, expires: sent + ttl, size: body.len() as u32, body: body.to_vec() })
    };
    assert_eq!(
        told(&chain),
        vec![
            (readers(&[bob, carol]), event(1, alice, 3600, b"sealed one")),
            (readers(&[alice]), event(2, alice, DEFAULT_TTL, b"sealed two")),
            (readers(&[alice]), event(3, bob, 60, b"sealed three")),
        ]
    );

    // Each reader's inbox has its own and no other's; the sender's has nothing of what it sent to others.
    assert_eq!((inbox_ids(&chain, alice), inbox_ids(&chain, bob), inbox_ids(&chain, carol)), (vec![2, 3], vec![1], vec![1]));
    let (id, row) = mail(&chain, bob, 1).unwrap();
    assert_eq!((id, row), (1, Held { from: "alice".into(), sent: at, expires: at + 3600, size: 10, body: psio::hex::to_hex_lower(b"sealed one") }));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_small_body_travels_in_its_event_and_a_larger_one_does_not(chain: psibase::Chain) -> Outcome {
    let [alice, bob, ..] = people(&chain)?;
    told(&chain);
    let small = vec![7u8; EVENT_INLINE_BODY];
    let large = vec![8u8; EVENT_INLINE_BODY + 1];
    send(&chain, alice, &[bob], 0, &small)?;
    send(&chain, alice, &[bob], 0, &large)?;
    let events = told(&chain);
    let [(_, Event::Mail(first)), (to, Event::Mail(second))] = &events[..] else { panic!("{events:?}") };
    assert_eq!((first.size as usize, &first.body), (EVENT_INLINE_BODY, &small));
    assert_eq!((second.size as usize, second.body.len(), to), (EVENT_INLINE_BODY + 1, 0, &readers(&[bob])));
    // What the event did not carry is read by its id.
    assert_eq!(mail(&chain, bob, second.id).unwrap().1.body, psio::hex::to_hex_lower(&large));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_mail_needs_chat_keys_at_both_ends(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _, mallory] = people(&chain)?;
    assert!(why(send(&chain, alice, &[mallory], 0, b"x")).contains("recipient has no chat key"));
    assert!(why(send(&chain, alice, &[bob, mallory], 0, b"x")).contains("recipient has no chat key"));
    assert!(why(send(&chain, alice, &[account!("nobody")], 0, b"x")).contains("recipient has no chat key"));
    assert!(why(send(&chain, mallory, &[bob], 0, b"x")).contains("sender has no chat key"));
    assert!(mail_ids(&chain).is_empty() && inbox_rows(&chain).is_empty());
    // With keys, both go through; the first id is still 1.
    Wrapper::push_from(&chain, mallory).setKeys(0, key(1), key(2)).get()?;
    assert_eq!(send(&chain, alice, &[bob, mallory], 0, b"x")?, 1);
    assert_eq!(send(&chain, mallory, &[bob], 0, b"x")?, 2);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_mail_has_1_to_32_recipients_each_named_once(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    let many = crowd(&chain, MAX_RECIPIENTS + 1)?;
    assert!(why(send(&chain, alice, &[], 0, b"x")).contains("a mail has 1 to 32 recipients"));
    assert!(why(send(&chain, alice, &many, 0, b"x")).contains("a mail has 1 to 32 recipients"));
    for twice in [vec![bob, bob], vec![bob, carol, bob], vec![alice, bob, carol, carol]] {
        assert!(why(send(&chain, alice, &twice, 0, b"x")).contains("a recipient is named once"));
    }
    assert!(mail_ids(&chain).is_empty());
    told(&chain);
    let id = send(&chain, alice, &many[..MAX_RECIPIENTS], 0, b"x")?;
    assert_eq!(head(&chain, id).unwrap().to, &many[..MAX_RECIPIENTS]);
    assert_eq!(inbox_rows(&chain).len(), MAX_RECIPIENTS);
    let events = told(&chain);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, readers(&many[..MAX_RECIPIENTS]));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_body_is_1_to_16384_bytes(chain: psibase::Chain) -> Outcome {
    let [alice, bob, ..] = people(&chain)?;
    assert!(why(send(&chain, alice, &[bob], 0, b"")).contains("a body is 1 to 16384 bytes"));
    assert!(why(send(&chain, alice, &[bob], 0, &vec![1; MAX_BODY + 1])).contains("a body is 1 to 16384 bytes"));
    assert!(mail_ids(&chain).is_empty());
    let largest: Vec<u8> = (0..MAX_BODY).map(|n| (n % 251) as u8).collect();
    let id = send(&chain, alice, &[bob], 0, &largest)?;
    assert_eq!(head(&chain, id).unwrap().size as usize, MAX_BODY);
    assert_eq!(body(&chain, id), Some(largest.clone()));
    assert_eq!(mail(&chain, bob, id).unwrap().1.body, psio::hex::to_hex_lower(&largest));
    assert_eq!(send(&chain, alice, &[bob], 0, &[9])?, id + 1);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_mail_is_kept_a_minute_to_30_days_and_30_days_if_not_said(chain: psibase::Chain) -> Outcome {
    let [alice, bob, ..] = people(&chain)?;
    assert_eq!((MIN_TTL, MAX_TTL, DEFAULT_TTL), (60, 2_592_000, 2_592_000));
    for bad in [1, MIN_TTL - 1, MAX_TTL + 1, u32::MAX] {
        assert!(why(send(&chain, alice, &[bob], bad, b"x")).contains("a mail is kept a minute to 30 days"), "{bad}");
    }
    assert!(mail_ids(&chain).is_empty());
    for (ttl, kept) in [(0, DEFAULT_TTL), (MIN_TTL, MIN_TTL), (MIN_TTL + 1, MIN_TTL + 1), (MAX_TTL, MAX_TTL)] {
        let at = now(&chain);
        let id = send(&chain, alice, &[bob], ttl, b"x")?;
        let row = head(&chain, id).unwrap();
        assert_eq!((row.sent, row.expires), (at, at + kept), "{ttl}");
    }
    Ok(())
}

// ------------------------------------------------------------------- expiry

/// Six mails from alice to bob and carol: 1 to 5 kept 300, 100, 200, 500
/// and 400 seconds, so that they expire in the order 2, 3, 1, 5, 4; and 6,
/// kept a day.
fn six_mails(chain: &Chain, alice: AccountNumber, to: &[AccountNumber]) -> Outcome {
    for (n, ttl) in [300, 100, 200, 500, 400, 86_400].into_iter().enumerate() {
        assert_eq!(send(chain, alice, to, ttl, b"sealed")?, n as u64 + 1);
    }
    assert_eq!(expiry_order(chain), vec![2, 3, 1, 5, 4, 6]);
    Ok(())
}

/// The ids that have a head, a body, and an inbox row: each must be the
/// same set as the others, for a mail is removed whole.
fn whole_mails(chain: &Chain, each_to: usize) -> Vec<u64> {
    let ids = mail_ids(chain);
    assert_eq!(body_ids(chain), ids, "a body for each head and no other");
    let mut expiring = expiry_order(chain);
    expiring.sort();
    assert_eq!(expiring, ids, "a place in the order of expiry for each head and no other");
    let mut addressed: Vec<u64> = inbox_rows(chain).iter().map(|(_, id)| *id).collect();
    assert_eq!(addressed.len(), ids.len() * each_to, "an inbox row for each recipient and no other");
    addressed.sort();
    addressed.dedup();
    assert_eq!(addressed, ids);
    ids
}

#[psibase::test_case(packages("Chat"))]
fn each_send_removes_at_most_2_expired_mails_the_oldest_first(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    six_mails(&chain, alice, &[bob, carol])?;
    assert_eq!(CLEAR_PER_SEND, 2);

    // Nothing has expired: a send removes nothing.
    assert_eq!(send(&chain, alice, &[bob, carol], 86_400, b"sealed")?, 7);
    assert_eq!(whole_mails(&chain, 2), vec![1, 2, 3, 4, 5, 6, 7]);

    // Five have expired. The next send removes the two that expired first, whole.
    pass(&chain, 600);
    assert_eq!(whole_mails(&chain, 2), vec![1, 2, 3, 4, 5, 6, 7], "time alone removes nothing");
    assert_eq!(send(&chain, bob, &[bob, carol], 86_400, b"sealed")?, 8);
    assert_eq!(whole_mails(&chain, 2), vec![1, 4, 5, 6, 7, 8]);
    assert_eq!(expiry_order(&chain), vec![1, 5, 4, 6, 7, 8]);
    for gone in [2, 3] {
        assert_eq!((head(&chain, gone), body(&chain, gone)), (None, None));
    }
    // The one after it, the next two.
    assert_eq!(send(&chain, carol, &[bob, carol], 86_400, b"sealed")?, 9);
    assert_eq!(whole_mails(&chain, 2), vec![4, 6, 7, 8, 9]);
    // Then the last; what has not expired stays.
    assert_eq!(send(&chain, alice, &[bob, carol], 86_400, b"sealed")?, 10);
    assert_eq!(whole_mails(&chain, 2), vec![6, 7, 8, 9, 10]);
    assert_eq!(send(&chain, alice, &[bob, carol], 86_400, b"sealed")?, 11);
    assert_eq!(whole_mails(&chain, 2), vec![6, 7, 8, 9, 10, 11]);

    // A send that is refused removes nothing.
    pass(&chain, 86_400);
    assert!(send(&chain, alice, &[bob, carol], 5, b"sealed").is_err());
    assert_eq!(whole_mails(&chain, 2), vec![6, 7, 8, 9, 10, 11]);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_sweep_removes_up_to_n_expired_mails_and_no_other(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    six_mails(&chain, alice, &[bob, carol])?;
    assert_eq!(MAX_SWEEP, 32);
    for bad in [0, MAX_SWEEP + 1, u8::MAX] {
        assert!(why(Wrapper::push_from(&chain, mallory).sweep(bad).get()).contains("1 to 32 mails are swept at a time"));
    }
    // Nothing has expired: nothing is removed, and that is not a failure.
    Wrapper::push_from(&chain, mallory).sweep(MAX_SWEEP).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![1, 2, 3, 4, 5, 6]);

    // A mail is gone at its time, not before: mail 2 (kept 100 seconds).
    let expires = head(&chain, 2).unwrap().expires;
    pass(&chain, (expires - 1 - now(&chain)) as i64);
    assert_eq!(now(&chain), expires - 1);
    Wrapper::push_from(&chain, mallory).sweep(1).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![1, 2, 3, 4, 5, 6]);
    // (The test chain gives each transaction a block of its own, a second after the last.)
    assert_eq!(now(&chain), expires);
    Wrapper::push_from(&chain, mallory).sweep(1).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![1, 3, 4, 5, 6]);

    // Anybody sweeps (mallory has no keys and no mail). Up to n, oldest first.
    pass(&chain, 600);
    told(&chain);
    Wrapper::push_from(&chain, mallory).sweep(2).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![4, 5, 6]);
    Wrapper::push_from(&chain, bob).sweep(MAX_SWEEP).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![6]);
    Wrapper::push_from(&chain, bob).sweep(1).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![6]);
    // Nobody could read those rows any more: removing them tells nothing.
    assert_eq!(told(&chain), vec![]);
    // The ids are not used again.
    assert_eq!(send(&chain, alice, &[bob, carol], 0, b"sealed")?, 7);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn the_queries_refuse_an_expired_mail_that_is_not_yet_removed(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    six_mails(&chain, alice, &[bob, carol])?;
    assert_eq!(inbox_ids(&chain, bob), vec![1, 2, 3, 4, 5, 6]);

    // To the second: mail 2 is read one second before its time and not at it.
    let expires = head(&chain, 2).unwrap().expires;
    pass(&chain, (expires - 1 - now(&chain)) as i64);
    let (rows, time) = inbox(&chain, bob);
    assert_eq!((time, rows.keys().copied().collect::<Vec<_>>()), (expires - 1, vec![1, 2, 3, 4, 5, 6]));
    assert!(mail(&chain, bob, 2).is_some());
    pass(&chain, 1);
    let (rows, time) = inbox(&chain, bob);
    assert_eq!((time, rows.keys().copied().collect::<Vec<_>>()), (expires, vec![1, 3, 4, 5, 6]));
    assert_eq!(mail(&chain, bob, 2), None);

    pass(&chain, 600);
    // Every row is still in the tables: no action has run.
    assert_eq!(whole_mails(&chain, 2), vec![1, 2, 3, 4, 5, 6]);
    for reader in [bob, carol] {
        assert_eq!(inbox_ids(&chain, reader), vec![6]);
        for id in 1..=5 {
            assert_eq!(mail(&chain, reader, id), None, "{id}");
        }
        assert!(mail(&chain, reader, 6).is_some());
    }
    // Removing them changes no answer.
    Wrapper::push_from(&chain, alice).sweep(MAX_SWEEP).get()?;
    assert_eq!(whole_mails(&chain, 2), vec![6]);
    assert_eq!(inbox_ids(&chain, bob), vec![6]);
    // An expired mail that is still there can be acknowledged by its reader, which removes it like any other.
    pass(&chain, 86_400);
    Wrapper::push_from(&chain, bob).ack(vec![6]).get()?;
    assert_eq!(head(&chain, 6).unwrap().to, vec![carol]);
    Ok(())
}

// ---------------------------------------------------------------------- ack

#[psibase::test_case(packages("Chat"))]
fn only_an_addressee_can_delete_a_mail(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    Wrapper::push_from(&chain, mallory).setKeys(0, key(1), key(2)).get()?;
    let id = send(&chain, alice, &[bob], 0, b"sealed")?;
    told(&chain);
    // A stranger, another user of the app, and the one who sent it: none is an addressee.
    for other in [mallory, carol, alice] {
        assert!(why(Wrapper::push_from(&chain, other).ack(vec![id]).get()).contains(NOT_YOURS), "{other}");
    }
    assert_eq!(whole_mails(&chain, 1), vec![id]);
    assert_eq!(head(&chain, id).unwrap().to, vec![bob]);
    assert_eq!(inbox_ids(&chain, bob), vec![id]);
    assert_eq!(told(&chain), vec![]);
    // Nor does sweeping delete what has not expired, whoever asks.
    Wrapper::push_from(&chain, mallory).sweep(MAX_SWEEP).get()?;
    assert_eq!(whole_mails(&chain, 1), vec![id]);
    // The addressee can.
    Wrapper::push_from(&chain, bob).ack(vec![id]).get()?;
    assert!(mail_ids(&chain).is_empty());
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_mail_is_kept_until_its_last_recipient_acknowledges(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    let id = send(&chain, alice, &[bob, carol], 0, b"sealed")?;
    let other = send(&chain, alice, &[bob, carol], 0, b"another")?;

    Wrapper::push_from(&chain, bob).ack(vec![id]).get()?;
    // Kept for carol: the head without bob, the body, the place in the order of expiry.
    assert_eq!(head(&chain, id).unwrap().to, vec![carol]);
    assert_eq!(body(&chain, id).as_deref(), Some(&b"sealed"[..]));
    assert_eq!(expiry_order(&chain), vec![id, other]);
    assert_eq!(inbox_rows(&chain), vec![(bob, other), (carol, id), (carol, other)]);
    assert_eq!((inbox_ids(&chain, bob), inbox_ids(&chain, carol)), (vec![other], vec![id, other]));
    assert_eq!(mail(&chain, bob, id), None, "acknowledged: no longer bob's to read");
    assert!(mail(&chain, carol, id).is_some());
    // A second acknowledgement by the same account is refused: the mail is no longer addressed to it.
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![id]).get()).contains(NOT_YOURS));

    // The last acknowledgement removes head, body and the place in the order of expiry.
    Wrapper::push_from(&chain, carol).ack(vec![id]).get()?;
    assert_eq!((head(&chain, id), body(&chain, id)), (None, None));
    assert_eq!(expiry_order(&chain), vec![other]);
    assert_eq!(whole_mails(&chain, 2), vec![other]);
    // And now it is gone to everybody, in those words.
    for anybody in [bob, carol, alice] {
        assert!(why(Wrapper::push_from(&chain, anybody).ack(vec![id]).get()).contains(NO_MAIL), "{anybody}");
    }
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![999]).get()).contains(NO_MAIL));
    // So is one that expired and was removed.
    pass(&chain, DEFAULT_TTL as i64 + 1);
    Wrapper::push_from(&chain, alice).sweep(1).get()?;
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![other]).get()).contains(NO_MAIL));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn an_acknowledgement_takes_1_to_64_mails_and_all_or_none(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    let mut ids = Vec::new();
    for _ in 0..MAX_ACK + 1 {
        ids.push(send(&chain, alice, &[bob], 0, b"sealed")?);
    }
    let carols = send(&chain, alice, &[carol], 0, b"sealed")?;
    let everything = mail_ids(&chain);
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![]).get()).contains("1 to 64 mails are acknowledged at a time"));
    assert!(why(Wrapper::push_from(&chain, bob).ack(ids.clone()).get()).contains("1 to 64 mails are acknowledged at a time"));
    // One that is not the sender's, one that does not exist, one named twice: nothing of the list is removed.
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![ids[0], ids[1], carols]).get()).contains(NOT_YOURS));
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![ids[0], 9999]).get()).contains(NO_MAIL));
    assert!(why(Wrapper::push_from(&chain, bob).ack(vec![ids[0], ids[1], ids[0]]).get()).contains(NO_MAIL));
    assert_eq!(whole_mails(&chain, 1), everything);

    told(&chain);
    Wrapper::push_from(&chain, bob).ack(ids[..MAX_ACK].to_vec()).get()?;
    assert_eq!(whole_mails(&chain, 1), vec![ids[MAX_ACK], carols]);
    assert_eq!(told(&chain), vec![(readers(&[bob]), Event::Acked(events::Acked { account: bob.value, ids: ids[..MAX_ACK].to_vec() }))]);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn an_acknowledgement_is_told_to_its_account_only(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    let first = send(&chain, alice, &[bob, carol], 0, b"sealed")?;
    let second = send(&chain, carol, &[bob], 0, b"sealed")?;
    told(&chain);
    Wrapper::push_from(&chain, bob).ack(vec![second, first]).get()?;
    Wrapper::push_from(&chain, carol).ack(vec![first]).get()?;
    // Neither the sender nor the other recipient is told: their inboxes did not change.
    assert_eq!(
        told(&chain),
        vec![
            (readers(&[bob]), Event::Acked(events::Acked { account: bob.value, ids: vec![second, first] })),
            (readers(&[carol]), Event::Acked(events::Acked { account: carol.value, ids: vec![first] })),
        ]
    );
    Ok(())
}

// ------------------------------------------------------------------- signal

#[psibase::test_case(packages("Chat"))]
fn a_signal_reaches_its_readers_and_is_stored_nowhere(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    told(&chain);
    // A reader needs no keys and no mail: a signal is only heard.
    Wrapper::push_from(&chain, alice).signal(vec![bob, carol, mallory], b"sealed offer".to_vec()).get()?;
    Wrapper::push_from(&chain, bob).signal(vec![alice], vec![5; MAX_SIGNAL]).get()?;
    assert_eq!(
        told(&chain),
        vec![
            (readers(&[bob, carol, mallory]), Event::Signal(events::Signal { from: alice.value, data: b"sealed offer".to_vec() })),
            (readers(&[alice]), Event::Signal(events::Signal { from: bob.value, data: vec![5; MAX_SIGNAL] })),
        ]
    );
    assert!(mail_ids(&chain).is_empty() && body_ids(&chain).is_empty() && inbox_rows(&chain).is_empty());
    assert_eq!(chain.open::<Counter, CounterTable>().get_index_pk().iter().count(), 0, "no id was used");
    for reader in [alice, bob, carol] {
        assert!(inbox_ids(&chain, reader).is_empty());
    }
    // The next mail is the first.
    assert_eq!(send(&chain, alice, &[bob], 0, b"sealed")?, 1);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_signal_is_1_to_1900_bytes_for_1_to_64_readers_from_an_account_with_keys(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    told(&chain);
    let signal = |from: AccountNumber, to: Vec<AccountNumber>, data: Vec<u8>| why(Wrapper::push_from(&chain, from).signal(to, data).get());
    assert!(signal(alice, vec![bob], vec![]).contains("a signal is 1 to 1900 bytes"));
    assert!(signal(alice, vec![bob], vec![1; MAX_SIGNAL + 1]).contains("a signal is 1 to 1900 bytes"));
    let many: Vec<AccountNumber> = (0..MAX_SIGNAL_READERS as u64 + 1).map(|n| AccountNumber::new(alice.value + 1000 + n)).collect();
    assert!(signal(alice, vec![], vec![1]).contains("a signal has 1 to 64 readers"));
    assert!(signal(alice, many.clone(), vec![1]).contains("a signal has 1 to 64 readers"));
    assert!(signal(alice, vec![bob, carol, bob], vec![1]).contains("a reader is named once"));
    assert!(signal(mallory, vec![bob], vec![1]).contains("sender has no chat key"));
    assert_eq!(told(&chain), vec![]);

    // The largest: 64 readers and 1900 bytes fit one event.
    assert_eq!(signal(alice, many[..MAX_SIGNAL_READERS].to_vec(), vec![9; MAX_SIGNAL]), "");
    assert_eq!(told(&chain), vec![(readers(&many[..MAX_SIGNAL_READERS]), Event::Signal(events::Signal { from: alice.value, data: vec![9; MAX_SIGNAL] }))]);
    Ok(())
}

// ------------------------------------------------------------------ queries

#[psibase::test_case(packages("Chat"))]
fn an_inbox_and_a_mail_are_answered_to_their_user_only(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    let id = send(&chain, alice, &[bob], 0, b"sealed")?;
    let refused = "permission denied: this is answered to 'bob' only, signed in to chat";
    let inbox = "query { inbox(user: \"bob\") { nodes { id } } }";
    let one = format!("query {{ mail(user: \"bob\", id: {id}) {{ id body }} }}");
    // The sender, another user, an account with nothing, and nobody: the same words.
    for other in [Some(alice), Some(carol), Some(mallory), None] {
        for query in [inbox, one.as_str()] {
            let reply = ask(&chain, other, query);
            assert_eq!(reply["errors"][0]["message"], refused, "{other:?} {query}: {reply}");
            assert!(reply["data"].as_object().unwrap().values().all(|field| field.is_null()), "{reply}");
        }
    }
    // The same words whatever the answer would have been: a mail that does not exist, an account with no mail.
    for query in ["query { mail(user: \"bob\", id: 999) { id } }", "query { inbox(user: \"carol\") { nodes { id } } }", "query { inbox(user: \"nobody\") { nodes { id } } }"] {
        let reply = ask(&chain, Some(alice), query);
        assert!(reply["errors"][0]["message"].as_str().unwrap().starts_with("permission denied: this is answered to '"), "{reply}");
    }
    // To its user.
    assert_eq!(number(&answer(&chain, Some(bob), inbox)["inbox"]["nodes"][0]["id"]), id);
    assert_eq!(answer(&chain, Some(bob), &one)["mail"]["body"], psio::hex::to_hex_lower(b"sealed"));
    // A mail that is another's, or nobody's, is none to the one who asks about its own.
    assert_eq!(mail(&chain, carol, id), None);
    assert_eq!(mail(&chain, alice, id), None, "the sender is not a reader");
    assert_eq!(mail(&chain, bob, 999), None);
    // Only the node says which app a request came through: what a client writes under that name is taken off,
    // and changes nothing either way. (A request that did come through another app's page is told what
    // anybody is told, as in Forum's query service; no test chain here has such an app to ask through.)
    assert_eq!(number(&ask_through(&chain, Some(bob), true, inbox)["data"]["inbox"]["nodes"][0]["id"]), id);
    assert_eq!(ask_through(&chain, None, true, inbox)["errors"][0]["message"], refused);
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn the_key_directory_is_public(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _, mallory] = people(&chain)?;
    let at = keys(&chain, bob).unwrap().set_at;
    for asker in [None, Some(mallory), Some(alice)] {
        let data = answer(&chain, asker, "query { keys(account: \"bob\") { account version encKey signKey setAt } none: keys(account: \"mallory\") { version } }");
        assert_eq!(data["keys"], serde_json::json!({"account": "bob", "version": 1, "encKey": psio::hex::to_hex_lower(&key(1)), "signKey": psio::hex::to_hex_lower(&key(11)), "setAt": at}));
        assert!(data["none"].is_null());
    }
    Wrapper::push_from(&chain, bob).setKeys(1, key(4), key(5)).get()?;
    let data = answer(&chain, None, "query { keysOf(accounts: [\"bob\", \"mallory\", \"alice\", \"nobody\"]) { account version encKey } }");
    assert_eq!(
        data["keysOf"],
        serde_json::json!([
            {"account": "bob", "version": 2, "encKey": psio::hex::to_hex_lower(&key(4))},
            null,
            {"account": "alice", "version": 1, "encKey": psio::hex::to_hex_lower(&key(0))},
            null,
        ])
    );
    let names = |count: usize| (0..count).map(|n| format!("\"x{}\"", (b'a' + (n % 26) as u8) as char)).collect::<Vec<_>>().join(", ");
    assert_eq!(answer(&chain, None, &format!("query {{ keysOf(accounts: [{}]) {{ version }} }}", names(MAX_RECIPIENTS)))["keysOf"].as_array().unwrap().len(), MAX_RECIPIENTS);
    let reply = ask(&chain, None, &format!("query {{ keysOf(accounts: [{}]) {{ version }} }}", names(MAX_RECIPIENTS + 1)));
    assert_eq!(reply["errors"][0]["message"], "at most 32 accounts", "{reply}");
    Ok(())
}

/// WHO CAN BE WRITTEN TO: whether a name is an account at all (Accounts'
/// word, asked by the query service), and its chat keys. The three cases a
/// picker tells apart: no such account; an account that never opened Chat;
/// one with keys.
#[psibase::test_case(packages("Chat"))]
fn an_account_is_known_to_exist_whether_or_not_it_has_chat_keys(chain: psibase::Chain) -> Outcome {
    let [alice, _, _, mallory] = people(&chain)?;
    for asker in [None, Some(mallory), Some(alice)] {
        let data = answer(
            &chain,
            asker,
            "query { ready: account(name: \"bob\") { account exists keys { account version encKey signKey } } unopened: account(name: \"mallory\") { account exists keys { version } } none: account(name: \"nobody\") { account exists keys { version } } }",
        );
        assert_eq!(data["ready"], serde_json::json!({"account": "bob", "exists": true, "keys": {"account": "bob", "version": 1, "encKey": psio::hex::to_hex_lower(&key(1)), "signKey": psio::hex::to_hex_lower(&key(11))}}));
        assert_eq!(data["unopened"], serde_json::json!({"account": "mallory", "exists": true, "keys": null}));
        assert_eq!(data["none"], serde_json::json!({"account": "nobody", "exists": false, "keys": null}));
    }
    // An account of the chain itself (a service) is an account like any other: it exists, and has no chat keys.
    let data = answer(&chain, None, "query { accountsOf(accounts: [\"chat\", \"accounts\", \"alice\", \"nobody\", \"mallory\"]) { account exists keys { version } } }");
    assert_eq!(
        data["accountsOf"],
        serde_json::json!([
            {"account": "chat", "exists": true, "keys": null},
            {"account": "accounts", "exists": true, "keys": null},
            {"account": "alice", "exists": true, "keys": {"version": 1}},
            {"account": "nobody", "exists": false, "keys": null},
            {"account": "mallory", "exists": true, "keys": null},
        ])
    );
    // The moment it sets keys it is ready; the moment an account is made it exists.
    Wrapper::push_from(&chain, mallory).setKeys(0, key(7), key(8)).get()?;
    chain.new_account(account!("nobody"))?;
    let data = answer(&chain, None, "query { accountsOf(accounts: [\"mallory\", \"nobody\"]) { exists keys { version encKey } } }");
    assert_eq!(data["accountsOf"], serde_json::json!([{"exists": true, "keys": {"version": 1, "encKey": psio::hex::to_hex_lower(&key(7))}}, {"exists": true, "keys": null}]));
    let names = |count: usize| (0..count).map(|n| format!("\"x{}\"", (b'a' + (n % 26) as u8) as char)).collect::<Vec<_>>().join(", ");
    assert_eq!(answer(&chain, None, &format!("query {{ accountsOf(accounts: [{}]) {{ exists }} }}", names(MAX_RECIPIENTS)))["accountsOf"].as_array().unwrap().len(), MAX_RECIPIENTS);
    let reply = ask(&chain, None, &format!("query {{ accountsOf(accounts: [{}]) {{ exists }} }}", names(MAX_RECIPIENTS + 1)));
    assert_eq!(reply["errors"][0]["message"], "at most 32 accounts", "{reply}");
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn an_inbox_is_read_a_page_at_a_time_in_the_order_of_ids(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _] = people(&chain)?;
    // bob's mail is ids 1, 3, 5, ..., 13; carol's lies between.
    let mut bobs = Vec::new();
    for n in 0..7u8 {
        bobs.push(send(&chain, if n % 2 == 0 { alice } else { carol }, &[bob], 0, &[n])?);
        send(&chain, alice, &[carol], 0, b"not bob's")?;
    }
    assert_eq!(bobs, [1, 3, 5, 7, 9, 11, 13]);
    let ids = |page: &(Vec<(u64, Held)>, serde_json::Value)| page.0.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    let info = |page: &(Vec<(u64, Held)>, serde_json::Value), name: &str| page.1[name].clone();

    let first = inbox_page(&chain, bob, ", first: 3");
    assert_eq!(ids(&first), [1, 3, 5]);
    assert_eq!((info(&first, "hasNextPage"), info(&first, "hasPreviousPage")), (true.into(), false.into()));
    assert_eq!((info(&first, "startCursor"), info(&first, "endCursor")), ("0000000000000001".into(), "0000000000000005".into()));
    assert_eq!(first.0[1].1, Held { from: "carol".into(), sent: head(&chain, 3).unwrap().sent, expires: head(&chain, 3).unwrap().expires, size: 1, body: "01".into() });
    let second = inbox_page(&chain, bob, ", first: 3, after: \"0000000000000005\"");
    assert_eq!(ids(&second), [7, 9, 11]);
    assert_eq!((info(&second, "hasNextPage"), info(&second, "hasPreviousPage")), (true.into(), true.into()));
    let third = inbox_page(&chain, bob, &format!(", first: 3, after: {}", info(&second, "endCursor")));
    assert_eq!((ids(&third), info(&third, "hasNextPage")), (vec![13], false.into()));
    // A cursor need not be a row of the list: it is a place in it.
    assert_eq!(ids(&inbox_page(&chain, bob, ", after: \"0000000000000006\"")), [7, 9, 11, 13]);
    assert_eq!(ids(&inbox_page(&chain, bob, ", after: \"ffffffffffffffff\"")), [0u64; 0]);
    // Without `first`, 25; never more than 50; none for 0 or less, with more to come.
    assert_eq!(ids(&inbox_page(&chain, bob, "")), bobs);
    assert_eq!(ids(&inbox_page(&chain, bob, ", first: 100000")), bobs);
    for none in [0, -3] {
        let page = inbox_page(&chain, bob, &format!(", first: {none}"));
        assert_eq!((ids(&page), info(&page, "hasNextPage"), info(&page, "endCursor")), (vec![], true.into(), serde_json::Value::Null));
    }
    for bad in ["zz", "5", "00000000000000zz", "00000000000000050"] {
        let reply = ask(&chain, Some(bob), &format!("query {{ inbox(user: \"bob\", after: \"{bad}\") {{ nodes {{ id }} }} }}"));
        assert_eq!(reply["errors"][0]["message"], "not a cursor of this list", "{bad}: {reply}");
    }
    // An account with no mail has an empty inbox, not an error.
    let empty = inbox_page(&chain, alice, "");
    assert_eq!((ids(&empty), info(&empty, "hasNextPage"), info(&empty, "endCursor")), (vec![], false.into(), serde_json::Value::Null));
    Ok(())
}

#[psibase::test_case(packages("Chat"))]
fn a_page_of_an_inbox_holds_at_most_50_mails_and_256_kib_of_bodies(chain: psibase::Chain) -> Outcome {
    let [alice, bob, ..] = people(&chain)?;
    // 20 mails of the largest size: 320 KiB.
    let large = vec![3u8; MAX_BODY];
    for _ in 0..20 {
        send(&chain, alice, &[bob], 0, &large)?;
    }
    let (rows, info) = inbox_page(&chain, bob, ", first: 50");
    assert_eq!(rows.iter().map(|(id, _)| *id).collect::<Vec<_>>(), (1..=16).collect::<Vec<u64>>(), "16 bodies are 256 KiB");
    assert_eq!((info["hasNextPage"].clone(), info["endCursor"].clone()), (true.into(), "0000000000000010".into()));
    let (rows, info) = inbox_page(&chain, bob, ", first: 50, after: \"0000000000000010\"");
    assert_eq!((rows.len(), rows[0].0, info["hasNextPage"].clone()), (4, 17, false.into()));
    assert!(rows.iter().all(|(_, row)| row.body.len() == 2 * MAX_BODY));
    // A page is held to its bytes, never to nothing: one mail is always returned.
    assert_eq!(inbox_page(&chain, bob, ", first: 1").0.len(), 1);

    // 60 small mails: 50 to a page.
    Wrapper::push_from(&chain, bob).ack((1..=20).collect()).get()?;
    for _ in 0..60 {
        send(&chain, alice, &[bob], 0, b"small")?;
    }
    let (rows, info) = inbox_page(&chain, bob, ", first: 1000");
    assert_eq!((rows.len(), info["hasNextPage"].clone()), (50, true.into()));
    assert_eq!(inbox_ids(&chain, bob), (21..=80).collect::<Vec<u64>>());
    Ok(())
}

/// Expired mail that nobody removed is looked at and left out, and a page
/// looks at no more than 200 rows: so a page can be empty and still say
/// where the next begins.
#[psibase::test_case(packages("Chat"))]
fn a_page_walks_a_bounded_number_of_expired_rows(chain: psibase::Chain) -> Outcome {
    let [alice, bob, ..] = people(&chain)?;
    // 205 mails that will expire; the block is finished now and then so that none grows too large.
    for n in 0..205 {
        Wrapper::push_from(&chain, alice).send(vec![bob], 3600, vec![1]).get()?;
        if n % 50 == 49 {
            chain.start_block();
        }
    }
    pass(&chain, 7200);
    // A send removes 2 of them (ids 1 and 2): 203 are left, and one that is live after them.
    let live = send(&chain, alice, &[bob], 0, b"live")?;
    assert_eq!((live, mail_ids(&chain).len()), (206, 204));

    let (rows, info) = inbox_page(&chain, bob, ", first: 10");
    assert_eq!((rows.len(), info["hasNextPage"].clone(), info["startCursor"].clone()), (0, true.into(), serde_json::Value::Null));
    // It looked at rows 3 to 202, and says so.
    assert_eq!(info["endCursor"], format!("{:016x}", 202));
    let (rows, info) = inbox_page(&chain, bob, &format!(", first: 10, after: {}", info["endCursor"]));
    assert_eq!((rows.iter().map(|(id, _)| *id).collect::<Vec<_>>(), info["hasNextPage"].clone()), (vec![live], false.into()));
    // Followed by `hasNextPage`, the inbox is what it should be.
    assert_eq!(inbox_ids(&chain, bob), vec![live]);
    Ok(())
}

/// The query service has two doors and no other, `POST /pql` and
/// `GET /pql-schema`, and serves the site from Files.
#[psibase::test_case(packages("Chat"))]
fn the_query_service_answers_pql_and_serves_the_site_from_files(chain: psibase::Chain) -> Outcome {
    let [alice, bob, ..] = people(&chain)?;
    send(&chain, alice, &[bob], 0, b"sealed")?;
    for query in [
        "{ headBlock time }",
        "{ keys(account: \"alice\") { account version encKey signKey setAt } keysOf(accounts: [\"alice\", \"bob\"]) { account version encKey signKey setAt } }",
        "{ inbox(user: \"bob\", first: 5) { edges { cursor node { id from sent expires size body } } nodes { id } pageInfo { hasNextPage hasPreviousPage startCursor endCursor } } }",
        "{ mail(user: \"bob\", id: 1) { id from sent expires size body } }",
    ] {
        let reply = ask(&chain, Some(bob), query);
        assert!(reply.get("errors").is_none(), "{query}: {reply}");
        let data = reply["data"].as_object().unwrap_or_else(|| panic!("{query}: {reply}"));
        assert!(!data.is_empty() && data.keys().all(|key| query.contains(key.as_str())), "{query}: {reply}");
    }
    // The block and the time an answer was read at: the time is what an action run now is given.
    let read = answer(&chain, None, "{ headBlock time }");
    assert_eq!(number(&read["time"]) as u32, now(&chain));
    assert!(number(&read["headBlock"]) > 0);
    // A query that does not meet the schema is refused by the client, unsent.
    assert!(ask(&chain, Some(bob), "{ noSuchField }")["errors"].to_string().contains("noSuchField"));

    let login = chain.login(bob, CHAT)?;
    assert_eq!(chain.get(CHAT, "/pql-schema")?.status, 200);
    let not_pql = chain.post_auth(CHAT, "/pql", HttpBody { contentType: "application/octet-stream".into(), body: b"{ time }".to_vec().into() }, &login)?;
    assert_eq!((not_pql.status, not_pql.body.first().copied()), (200, Some(1)), "refused, in the answer");
    assert_eq!(chain.get(CHAT, "/graphiql.html")?.status, 404);
    // The schema as text, where this chain's `http` writes it out (`http+2`).
    let sdl = chain.get(CHAT, "/graphql")?;
    if sdl.status == 200 {
        println!("SCHEMA-BEGIN\n{}\nSCHEMA-END", String::from_utf8_lossy(&sdl.body));
    }

    // The site is kept in Files (the folder `site` of chat's files), not in `sites`.
    let reply = chain.http(&HttpRequest {
        host: "chat.psibase.io".into(),
        method: "GET".into(),
        target: "/index.html".into(),
        contentType: "".into(),
        body: Vec::new().into(),
        headers: vec![HttpHeader::new("Accept-Encoding", "gzip, deflate, br, zstd")],
    })?;
    assert_eq!(reply.status, 200);
    Ok(())
}

// ------------------------------------------------------------------- replay

/// Applies one event to a reader's copy of its inbox, reading nothing
/// else. A mail too large for its event is held without its body and
/// named in `fetch`: the one read an event asks for (`mail(user, id)`).
fn apply(inbox: &mut BTreeMap<u64, Held>, fetch: &mut Vec<u64>, event: &Event) {
    match event {
        Event::Mail(mail) => {
            let whole = mail.body.len() == mail.size as usize;
            if !whole {
                fetch.push(mail.id);
            }
            let row = Held { from: AccountNumber::new(mail.from).to_string(), sent: mail.sent, expires: mail.expires, size: mail.size, body: psio::hex::to_hex_lower(&mail.body) };
            inbox.insert(mail.id, row);
        }
        Event::Acked(acked) => {
            for id in &acked.ids {
                inbox.remove(id);
            }
        }
        // Keys, signals and the registry of rooms change no inbox.
        _ => {}
    }
}

/// What a reader does when the chain's time reaches `time`, by itself.
fn drop_expired(inbox: &mut BTreeMap<u64, Held>, time: u32) {
    inbox.retain(|_, row| row.expires > time);
}

/// An inbox, then the events its reader is sent, applied in order with
/// nothing else read (but the body of a mail too large for its event), and
/// the rows dropped at their time, give what the inbox query answers now.
/// Every action that changes an inbox is run: `send`, `ack`, and the two
/// that remove expired mail (`send` and `sweep`), which change no answer.
#[psibase::test_case(packages("Chat"))]
fn an_inbox_and_its_events_give_the_inbox_again(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, mallory] = people(&chain)?;
    send(&chain, alice, &[bob, carol], 0, b"before")?;
    send(&chain, carol, &[bob], 300, b"before, short")?;
    told(&chain);

    let everyone = [alice, bob, carol];
    let mut copies: Vec<BTreeMap<u64, Held>> = everyone.iter().map(|reader| inbox(&chain, *reader).0).collect();
    assert_eq!(copies[1].len(), 2);

    // Applies what was emitted since the last step, to each reader what it is sent, and compares.
    let step = |copies: &mut Vec<BTreeMap<u64, Held>>, what: &str| {
        let events = told(&chain);
        for (reader, copy) in everyone.iter().zip(copies.iter_mut()) {
            let mut fetch = Vec::new();
            for (audience, event) in &events {
                if audience.includes(Some(reader.value)) {
                    apply(copy, &mut fetch, event);
                }
            }
            for id in fetch {
                copy.get_mut(&id).unwrap().body = mail(&chain, *reader, id).unwrap().1.body;
            }
            let (fresh, time) = inbox(&chain, *reader);
            drop_expired(copy, time);
            assert_eq!(*copy, fresh, "{what}: {reader}");
        }
        events.len()
    };

    send(&chain, alice, &[bob], 600, b"one")?;
    send(&chain, bob, &[alice, bob, carol], 0, b"to all, the sender too")?;
    send(&chain, carol, &[alice], 86_400, &vec![4; EVENT_INLINE_BODY])?;
    assert_eq!(step(&mut copies, "sends"), 3);

    // A mail too large for its event.
    send(&chain, alice, &[bob, carol], 0, &vec![5; MAX_BODY])?;
    send(&chain, alice, &[carol], 0, &vec![6; EVENT_INLINE_BODY + 1])?;
    assert_eq!(step(&mut copies, "large mails"), 2);

    // Acknowledgements: one of two recipients, then the last; several at once.
    Wrapper::push_from(&chain, bob).ack(vec![1]).get()?;
    assert_eq!(step(&mut copies, "one of two acknowledges"), 1);
    Wrapper::push_from(&chain, carol).ack(vec![1, 6]).get()?;
    Wrapper::push_from(&chain, bob).ack(vec![4]).get()?;
    assert!(Wrapper::push_from(&chain, bob).ack(vec![4]).get().is_err());
    assert_eq!(step(&mut copies, "more acknowledgements"), 2);

    // Other accounts' actions that change no inbox of these: keys, signals.
    Wrapper::push_from(&chain, mallory).setKeys(0, key(1), key(2)).get()?;
    Wrapper::push_from(&chain, alice).signal(vec![bob, carol], b"ring".to_vec()).get()?;
    assert_eq!(step(&mut copies, "keys and signals"), 2);

    // Time passes: mail 2 (300 seconds) expires, and no event says so.
    pass(&chain, 400);
    assert_eq!(step(&mut copies, "one expired"), 0);
    assert!(!copies[1].contains_key(&2) && copies[1].contains_key(&3));
    // Then mail 3 (600 seconds); a send clears what expired and adds a row.
    pass(&chain, 400);
    send(&chain, mallory, &[bob, alice], 0, b"after")?;
    assert_eq!(head(&chain, 2), None);
    assert_eq!(step(&mut copies, "a send that cleared"), 1);
    Wrapper::push_from(&chain, mallory).sweep(MAX_SWEEP).get()?;
    assert_eq!(step(&mut copies, "a sweep"), 0);
    // An acknowledgement of a mail that expired and is still there.
    pass(&chain, 86_400);
    Wrapper::push_from(&chain, alice).ack(vec![5]).get()?;
    assert_eq!(step(&mut copies, "an expired mail acknowledged"), 1);

    assert_eq!(copies[1].keys().copied().collect::<Vec<_>>(), inbox_ids(&chain, bob));
    assert!(!copies[0].is_empty() && !copies[1].is_empty() && !copies[2].is_empty(), "something is left to compare: {copies:?}");
    Ok(())
}

// ------------------------------------------------- the client plugin's queries

/// The client plugin's one module of query text and answer reading, from
/// its source: the plugin imports its host and cannot be linked here.
#[path = "../../client-plugin/src/answers.rs"]
#[allow(dead_code)]
mod answers;

/// A text of the plugin's, asked as its host asks it (GraphQL text,
/// compiled, the pql answer written as a GraphQL response's JSON): the
/// answer's bytes, for the plugin's own readers.
fn plugin_asks(chain: &Chain, user: AccountNumber, query: &str) -> Vec<u8> {
    serde_json::to_vec(&ask(chain, Some(user), query)).unwrap()
}

/// Every query text the client plugin sends is answered by the real query
/// service, and the plugin's readers take the answers: the key directory
/// (in the order asked, none for an account without keys), the inbox a
/// page at a time by its cursor (60 mails: 50 and 10), one mail by its id,
/// and the subscription's query. What is refused is a failure in the
/// service's words, not an empty answer.
#[psibase::test_case(packages("Chat"))]
fn the_client_plugins_query_texts_are_answered_and_its_readers_take_the_answers(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol, _mallory] = people(&chain)?;

    // The key directory.
    let names = ["bob".to_string(), "mallory".to_string(), "alice".to_string()];
    let rows = answers::read_keys(&plugin_asks(&chain, alice, &answers::keys_of(&names))).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], Some(answers::KeyRow { account: "bob".into(), version: 1, enc_key: key(1), sign_key: key(11) }));
    assert_eq!(rows[1], None);
    assert_eq!(rows[2], Some(answers::KeyRow { account: "alice".into(), version: 1, enc_key: key(0), sign_key: key(10) }));
    Wrapper::push_from(&chain, bob).setKeys(1, key(4), key(14)).get()?;
    let rows = answers::read_keys(&plugin_asks(&chain, alice, &answers::keys_of(&names[..1]))).unwrap();
    assert_eq!(rows, [Some(answers::KeyRow { account: "bob".into(), version: 2, enc_key: key(4), sign_key: key(14) })]);
    // The most one question names.
    let many: Vec<String> = (0..answers::MAX_KEYS).map(|n| if n == 7 { "carol".to_string() } else { format!("nobody{n}") }).collect();
    let rows = answers::read_keys(&plugin_asks(&chain, alice, &answers::keys_of(&many))).unwrap();
    assert_eq!(rows.iter().filter(|row| row.is_some()).count(), 1);
    assert_eq!(rows[7].as_ref().unwrap().account, "carol");

    // Who exists, and who has keys: an account that never opened Chat, one that did, and a name nobody has.
    let asked = ["bob".to_string(), "mallory".to_string(), "nobody".to_string(), "chat".to_string()];
    let known = answers::read_accounts(&plugin_asks(&chain, alice, &answers::accounts_of(&asked))).unwrap();
    assert_eq!(
        known,
        [
            answers::Known { account: "bob".into(), exists: true, keys: Some(answers::KeyRow { account: "bob".into(), version: 2, enc_key: key(4), sign_key: key(14) }) },
            answers::Known { account: "mallory".into(), exists: true, keys: None },
            answers::Known { account: "nobody".into(), exists: false, keys: None },
            answers::Known { account: "chat".into(), exists: true, keys: None },
        ]
    );
    assert_eq!(answers::read_accounts(&plugin_asks(&chain, alice, &answers::accounts_of(&many))).unwrap().iter().filter(|known| known.exists).count(), 1);

    // 60 mails for bob, one of them too large for an event.
    let mut sent = Vec::new();
    for n in 0..60u32 {
        let body = if n == 3 { vec![7u8; EVENT_INLINE_BODY + 1] } else { format!("mail {n}").into_bytes() };
        let from = if n % 2 == 0 { alice } else { carol };
        sent.push((send(&chain, from, &[bob], 0, &body)?, from, body));
        if n % 10 == 9 {
            chain.start_block();
        }
    }

    // The inbox, as the plugin reads it at start: a page, and the page after its end.
    let first = answers::read_inbox(&plugin_asks(&chain, bob, &answers::inbox("bob", None, true))).unwrap();
    assert_eq!((first.mails.len(), first.more), (answers::INBOX_PAGE as usize, true));
    let second = answers::read_inbox(&plugin_asks(&chain, bob, &answers::inbox("bob", first.end.as_deref(), true))).unwrap();
    assert_eq!((second.mails.len(), second.more), (10, false));
    let all: Vec<&answers::MailRow> = first.mails.iter().chain(&second.mails).collect();
    for (row, (id, from, body)) in all.iter().zip(&sent) {
        assert_eq!((row.id, row.from.as_str(), &row.body, row.size as usize), (*id, from.to_string().as_str(), body, body.len()));
        assert!(row.expires > row.sent);
    }
    // Without the bodies: the same mails.
    let heads = answers::read_inbox(&plugin_asks(&chain, bob, &answers::inbox("bob", None, false))).unwrap();
    assert_eq!(heads.mails.iter().map(|row| row.id).collect::<Vec<_>>(), first.mails.iter().map(|row| row.id).collect::<Vec<_>>());
    assert!(heads.mails.iter().all(|row| row.body.is_empty() && row.size > 0));
    assert_eq!(heads.end, first.end);
    // An empty inbox is a page with nothing after it.
    let none = answers::read_inbox(&plugin_asks(&chain, carol, &answers::inbox("carol", None, true))).unwrap();
    assert_eq!((none.mails.len(), none.more), (0, false));

    // One mail by its id (what the plugin asks when an event came without its body).
    let (id, from, body) = &sent[3];
    let large = answers::read_mail(&plugin_asks(&chain, bob, &answers::mail("bob", *id))).unwrap().unwrap();
    assert_eq!((large.id, large.from, &large.body), (*id, from.to_string(), body));
    Wrapper::push_from(&chain, bob).ack(vec![*id]).get()?;
    assert_eq!(answers::read_mail(&plugin_asks(&chain, bob, &answers::mail("bob", *id))).unwrap(), None);
    let left = answers::read_inbox(&plugin_asks(&chain, bob, &answers::inbox("bob", None, false))).unwrap();
    assert!(left.mails.iter().all(|row| row.id != *id) && left.mails.len() == 50 && left.more);

    // Somebody else's inbox: refused, and the reader says so (not an empty page).
    let refused = answers::read_inbox(&plugin_asks(&chain, carol, &answers::inbox("bob", None, true)));
    assert!(refused.is_err(), "{refused:?}");
    assert!(answers::read_mail(&plugin_asks(&chain, carol, &answers::mail("bob", sent[0].0))).is_err());

    // What a subscription asks.
    assert!(answers::data(&plugin_asks(&chain, bob, answers::PULSE)).unwrap()["headBlock"].is_number());
    Ok(())
}

// The registry of rooms: its own file, with these helpers.
#[path = "rooms_tests.rs"]
mod rooms;
