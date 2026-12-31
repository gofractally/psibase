//! THE TWO LIVE FIELDS of the directory's plugin against a played host
//! (`common`): `changedKeys`, from this device's tables and answered
//! again by the plugin's own writes, and `publishedKeys`, the directory's
//! rows and answered again by the directory's event. Every read the
//! plugin has the host make is counted: what must not be read is shown by
//! the count. Each test names the fault it is there to catch.

mod common;

use common::*;
use key_roots_client_api::{
    fingerprint, key_kind, key_state, ChangedKeys, KeyOf, MAX_REMEMBERED_BY_APP,
};
use serde_json::{json, Value};

fn key_of(host: &mut Host, from: &str, account: &str, app: &str) -> KeyOf {
    host.call(from, "key_of", (account.to_string(), app.to_string()))
        .unwrap()
}

/// The app's plugin hands over what came beside a message from `account`.
fn came(host: &mut Host, account: &str, answer: &[u8]) {
    let said: Option<Vec<u8>> = host
        .call(
            APP,
            "key_reply",
            (
                account.to_string(),
                APP.to_string(),
                None::<Vec<u8>>,
                Some(answer.to_vec()),
            ),
        )
        .unwrap();
    assert_eq!(said, None);
}

/// An answer that names `ask`: its 16 bytes, then a box of a plain key's size filled with `fill`.
fn answer_to(ask: &[u8], fill: u8) -> Vec<u8> {
    let mut answer = ask[..16].to_vec();
    answer.extend_from_slice(&[fill; 50]);
    answer
}

/// The press on a listed key in the panel.
fn press(
    host: &mut Host,
    method: &str,
    account: &str,
    app: &str,
    now: &str,
) -> Result<bool, String> {
    host.call(
        PANEL,
        method,
        (account.to_string(), app.to_string(), now.to_string()),
    )
}

/// This device used bob's published key `was`; the directory holds `now`,
/// and the app's plugin found that out.
fn bob_changed(host: &mut Host, was: &[u8], now: &[u8]) {
    host.chain.insert("bob".into(), was.to_vec());
    assert_eq!(key_of(host, APP, "bob", APP).state, key_state::KEY);
    host.chain.insert("bob".into(), now.to_vec());
    assert_eq!(key_of(host, APP, "bob", APP).state, key_state::CHANGED);
}

/// bob's own key as the list says it.
fn bob_row(was: &[u8], now: &[u8]) -> Value {
    json!({"account": "bob", "app": "", "was": fingerprint(was), "now": fingerprint(now), "answer": false})
}

fn list(keys: Value) -> Value {
    json!({"keys": keys, "more": false, "full": []})
}

/// What the one-shot call answers, as the live field says the same thing.
fn as_live(list: &ChangedKeys) -> Value {
    json!({
        "keys": list.keys.iter().map(|key| json!({
            "account": key.account, "app": key.app, "was": key.was, "now": key.now, "answer": key.answer,
        })).collect::<Vec<_>>(),
        "more": list.more,
        "full": list.full,
    })
}

// FAULT: a member of a listed key is another's (`was` for `now`), a row
// of the directory loses its kind or its order, the first answer of the
// changed keys reads the node though the word is held, the published
// keys are read beside the subscription's own answer, or the live field
// says another thing than the one-shot call.
#[test]
fn the_first_answers_are_the_devices_tables_and_the_directorys_rows_member_by_member() {
    let mut host = Host::start();
    let (a, b) = (published(0), published(1));
    bob_changed(&mut host, &a, &b);
    host.node_has(40, &[("", 3), ("", 4), ("chat", 2), ("notes", 1)]);
    let both = Prepared::new(BOTH);
    let words = host.words_read();

    let query = host.watch(&both);
    let first = host.item(query);
    assert_eq!(both.failure(&first.answer), None);
    assert_eq!(
        both.field(&first.answer, "changedKeys"),
        list(json!([bob_row(&a, &b)]))
    );
    assert_eq!(
        both.field(&first.answer, "publishedKeys"),
        json!({"rows": [{"app": "", "kind": 3}, {"app": "", "kind": 4}, {"app": "chat", "kind": 2}, {"app": "notes", "kind": 1}], "more": false})
    );
    assert_eq!(
        (first.block, first.followed, first.pending),
        (40, true, false)
    );
    // The word `key_of` found the key changed by is held: the node is not read for it.
    assert_eq!(host.words_read(), words);
    // The published keys are the subscription's own answer: one subscription, of the directory's query, no read.
    assert_eq!(host.subscriptions.len(), 1);
    assert_eq!(host.subscriptions[0].1, OWN);
    assert_eq!(host.own_reads(), vec![]);

    // The one-shot call says the same, member by member (it reads the key now, as ever).
    let one_shot: ChangedKeys = host.call(PANEL, "changed_keys", ()).unwrap();
    assert_eq!(one_shot.keys.len(), 1);
    assert_eq!(both.field(&first.answer, "changedKeys"), as_live(&one_shot));
    assert_eq!(host.words_read(), words + 1);
    // (What it found is what was said: nothing is said again.)
    assert!(host.items(query).is_empty());
    assert_eq!(host.pauses, 0);
}

// FAULT: `key_of` notes a changed key and the open queries are not told;
// only one of them is; the list is made by reading the node for the key
// (or for the published keys); a query of the changed keys alone opens a
// subscription; the same finding again is said again.
#[test]
fn a_key_that_key_of_finds_changed_answers_every_open_query_again_and_nothing_is_read_for_it() {
    let mut host = Host::start();
    let (a, b) = (published(0), published(1));
    host.chain.insert("bob".into(), a.clone());
    key_of(&mut host, APP, "bob", APP);
    let changed = Prepared::new(CHANGED);
    let (one, two) = (host.watch(&changed), host.watch(&changed));
    for query in [one, two] {
        let first = host.item(query);
        assert_eq!(changed.field(&first.answer, "changedKeys"), list(json!([])));
        // (Kept current by this instance's own writes: said as followed, of no block.)
        assert_eq!((first.block, first.followed), (0, true));
    }

    host.chain.insert("bob".into(), b.clone());
    let reads = host.reads.len();
    // ANOTHER APP's plugin asks for bob's key in its own app.
    assert_eq!(
        key_of(&mut host, "chat", "bob", "chat").state,
        key_state::CHANGED
    );
    // The one read `key_of` makes for itself, and none for the list.
    assert_eq!(host.reads.len(), reads + 1);
    for query in [one, two] {
        let next = host.item(query);
        assert_eq!(
            changed.field(&next.answer, "changedKeys"),
            list(json!([bob_row(&a, &b)]))
        );
    }
    // Found again, as it is: nothing is said again, and nothing but `key_of`'s own read is made.
    assert_eq!(
        key_of(&mut host, "chat", "bob", "chat").state,
        key_state::CHANGED
    );
    assert_eq!(host.reads.len(), reads + 2);
    assert!(host.items(one).is_empty() && host.items(two).is_empty());
    // Nothing of this is the directory's events: no subscription, no read of the account's own keys, no pause.
    assert!(host.subscriptions.is_empty());
    assert_eq!((host.own_reads(), host.pauses), (vec![], 0));
}

// FAULT: an answer that differs is kept by `key_reply` and the open query
// is not told; the list reads the node for it; a dismissed answer stays
// listed until something else happens; Dismiss reads the node.
#[test]
fn an_answer_that_differs_is_listed_when_key_reply_keeps_it_and_gone_when_it_is_dismissed() {
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    let ask = key_of(&mut host, APP, "bob", APP).ask.expect("an ask");
    let (one, two) = (plain(&first, "one"), plain(&first, "two"));
    host.opens_as = Some((key_kind::PLAIN, one.clone()));
    came(&mut host, "bob", &answer_to(&ask, 1));
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    let opened = host.item(query);
    assert_eq!(
        changed.field(&opened.answer, "changedKeys"),
        list(json!([]))
    );

    // ANOTHER KEY than the one in use comes beside a message.
    host.opens_as = Some((key_kind::PLAIN, two.clone()));
    let reads = host.reads.len();
    came(&mut host, "bob", &answer_to(&ask, 2));
    // (`key_reply` reads the directory once for itself; the list reads nothing.)
    assert_eq!(host.reads.len(), reads + 1);
    let next = host.item(query);
    assert_eq!(
        changed.field(&next.answer, "changedKeys"),
        list(
            json!([{"account": "bob", "app": APP, "was": fingerprint(&one), "now": fingerprint(&two), "answer": true}])
        )
    );

    // DISMISS: answered again without it, from the tables alone.
    let reads = host.reads.len();
    assert_eq!(
        press(&mut host, "dismiss_key", "bob", APP, &fingerprint(&two)),
        Ok(true)
    );
    assert_eq!(host.reads.len(), reads);
    let next = host.item(query);
    assert_eq!(changed.field(&next.answer, "changedKeys"), list(json!([])));
}

// FAULT: an adopted key stays listed; Adopt makes more than its own one
// read; a key the directory holds as remembered again stays listed after
// a plugin read that (the word held is not replaced by the newer one).
#[test]
fn an_adopted_key_and_one_that_is_as_remembered_again_leave_the_list() {
    let mut host = Host::start();
    let (a, b) = (published(0), published(1));
    bob_changed(&mut host, &a, &b);
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    let opened = host.item(query);
    assert_eq!(
        changed.field(&opened.answer, "changedKeys"),
        list(json!([bob_row(&a, &b)]))
    );

    // ADOPT, of another key than the one shown: nothing, and nothing is said.
    assert_eq!(
        press(&mut host, "adopt_key", "bob", "", &fingerprint(&a)),
        Ok(false)
    );
    assert!(host.items(query).is_empty());
    // ADOPT: it reads the directory once (is it still the key that was shown?), and the list reads nothing.
    let reads = host.reads.len();
    assert_eq!(
        press(&mut host, "adopt_key", "bob", "", &fingerprint(&b)),
        Ok(true)
    );
    assert_eq!(host.reads.len(), reads + 1);
    let next = host.item(query);
    assert_eq!(changed.field(&next.answer, "changedKeys"), list(json!([])));

    // Changed again (back to the first key), and found by a plugin: listed, the other way round.
    host.chain.insert("bob".into(), a.clone());
    assert_eq!(key_of(&mut host, APP, "bob", APP).state, key_state::CHANGED);
    let next = host.item(query);
    assert_eq!(
        changed.field(&next.answer, "changedKeys"),
        list(json!([bob_row(&b, &a)]))
    );
    // The directory holds the remembered key again, and a plugin reads that: no longer one that changed.
    host.chain.insert("bob".into(), b.clone());
    let reads = host.reads.len();
    assert_eq!(
        key_of(&mut host, "chat", "bob", "chat").state,
        key_state::KEY
    );
    let next = host.item(query);
    assert_eq!(changed.field(&next.answer, "changedKeys"), list(json!([])));
    // (`key_of`'s own read, and none for the list.)
    assert_eq!(host.reads.len(), reads + 1);
    assert_eq!(host.store.len("ChangedKeyByNumber"), 0);
}

/// A hashed account: its registered name, and the text of its number.
const NAME: &str = "tkbznonku";
const NUMBER: &str = "#lahl5g6q6hxia";

// FAULT: the open query says a hashed account's changed key by the text
// of its number (the note holds the number, and the name is the host's to
// say), or does not say it at all.
#[test]
fn a_hashed_accounts_changed_key_is_said_to_the_open_query_by_the_accounts_name() {
    let mut host = Host::start();
    host.registry.insert(account(NAME).value, NAME.to_string());
    let (a, b) = (published(0), published(1));
    // The app's plugin uses the account's key, under THE TEXT OF ITS NUMBER.
    host.chain.insert(NAME.into(), a.clone());
    key_of(&mut host, APP, NUMBER, APP);
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    host.item(query);

    // THE KEY CHANGES, and the plugin finds that: the open query is answered again, with the key BY THE NAME.
    host.chain.insert(NAME.into(), b.clone());
    key_of(&mut host, APP, NUMBER, APP);
    let next = host.item(query);
    assert_eq!(
        changed.field(&next.answer, "changedKeys"),
        list(
            json!([{"account": NAME, "app": "", "was": fingerprint(&a), "now": fingerprint(&b), "answer": false}])
        )
    );
}

/// What a call about the account came to, and what the list says after it.
type CallAndList = (Result<(), String>, Value);

/// A hashed account's changed key is noted and listed to an open query;
/// THE HOST THEN HAS NO NAME FOR THE NUMBER, once (it answers the number's
/// own text), and `call` is made under the text of the number meanwhile;
/// the host says the name again and the list is made again from the words
/// held (a query is opened). What `call` came to and what that list says;
/// and, second, what both are to be: THE CALL FAILED IN THE WORDS FOR AN
/// ACCOUNT THE HOST CANNOT NAME (refused for any other reason it would
/// leave the note too, and show nothing), and the note is listed as it was.
fn listed_after(
    call: impl Fn(&mut Host, &[u8]) -> Result<(), String>,
) -> (CallAndList, CallAndList) {
    let mut host = Host::start();
    let number = account(NAME).value;
    host.registry.insert(number, NAME.to_string());
    let (a, b) = (published(0), published(1));
    host.chain.insert(NAME.into(), a.clone());
    key_of(&mut host, APP, NAME, APP);
    host.chain.insert(NAME.into(), b.clone());
    key_of(&mut host, APP, NAME, APP);
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    host.item(query);

    host.registry.clear();
    let came_to = call(&mut host, &b);
    host.registry.insert(number, NAME.to_string());

    let again = host.watch(&changed);
    let said = host.item(again);
    (
        (came_to, changed.field(&said.answer, "changedKeys")),
        (
            Err(format!(
                "the host could not say what the account {NUMBER} is called"
            )),
            list(
                json!([{"account": NAME, "app": "", "was": fingerprint(&a), "now": fingerprint(&b), "answer": false}]),
            ),
        ),
    )
}

// FAULT (the three that follow): where the host has no name for an
// account, a call about it answers or holds "no account", a word nobody
// read. That word takes the place of the directory's word on the noted
// key, the next making of the list erases the note by it, and the person
// is never shown the key that changed. The directory was not asked. Or
// the call is refused for another reason than the one these cases are
// about (the note is left then too): each holds the call's own words.
#[test]
fn a_note_outlives_a_key_of_under_the_numbers_text_while_the_host_has_no_name_for_it() {
    let (said, held) = listed_after(|host, _| {
        host.call::<_, KeyOf>(APP, "key_of", (NUMBER.to_string(), APP.to_string()))
            .map(|_| ())
    });
    assert_eq!(said, held);
}

#[test]
fn a_note_outlives_a_review_key_under_the_numbers_text_while_the_host_has_no_name_for_it() {
    let (said, held) = listed_after(|host, _| {
        host.call::<_, bool>(APP, "review_key", (NUMBER.to_string(), APP.to_string()))
            .map(|_| ())
    });
    assert_eq!(said, held);
}

#[test]
fn a_note_outlives_an_adopt_key_under_the_numbers_text_while_the_host_has_no_name_for_it() {
    let (said, held) = listed_after(|host, now| {
        press(host, "adopt_key", NUMBER, "", &fingerprint(now)).map(|_| ())
    });
    assert_eq!(said, held);
}

// FAULT: the host says, for a noted account's number, a text that is no
// name of that number (another account's name). The directory is asked
// by that name and the note is judged, and erased, by another account's
// keys; or the list is said whole and shorter, with no word that an
// account could not be asked about; or the note is erased.
#[test]
fn a_list_fails_in_words_where_the_host_says_another_accounts_name_and_the_note_stays() {
    let mut host = Host::start();
    let number = account(NAME).value;
    host.registry.insert(number, NAME.to_string());
    let (a, b) = (published(0), published(1));
    host.chain.insert(NAME.into(), a.clone());
    key_of(&mut host, APP, NAME, APP);
    host.chain.insert(NAME.into(), b.clone());
    key_of(&mut host, APP, NAME, APP);
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    host.item(query);

    // THE HOST SAYS THE NUMBER IS CALLED WHAT ANOTHER ACCOUNT IS CALLED, and the person has the list read again.
    // THE FIELD FAILS, in the words for it: the account could not be asked about.
    host.registry.insert(number, "bob".to_string());
    host.refresh().unwrap();
    let failed = host.item(query);
    assert_eq!(
        changed.failure(&failed.answer),
        Some(
            "the key roots directory could not be read: what the host said is not what the account is called"
                .to_string()
        )
    );

    // THE NOTE IS LEFT: the host says the name again, the list is read again, and the key is listed as it was.
    host.registry.insert(number, NAME.to_string());
    host.refresh().unwrap();
    let healed = host.item(query);
    assert_eq!(
        changed.field(&healed.answer, "changedKeys"),
        list(
            json!([{"account": NAME, "app": "", "was": fingerprint(&a), "now": fingerprint(&b), "answer": false}])
        )
    );
}

// FAULT: an app that became full is not said until something else
// happens; the list reads the node while an app only makes the device
// remember keys.
#[test]
fn an_app_that_is_full_is_said_when_it_becomes_so() {
    let mut host = Host::start();
    let first = published(0);
    host.anybody = Some(first.clone());
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    let opened = host.item(query);
    assert_eq!(
        changed.field(&opened.answer, "changedKeys"),
        list(json!([]))
    );
    // Each account the app asks about: its published key and an ask, two of the app's count.
    for n in 0..(MAX_REMEMBERED_BY_APP / 2) as usize {
        assert!(
            !key_of(&mut host, APP, &format!("u{n}"), APP).unremembered,
            "{n}"
        );
    }
    assert!(host.items(query).is_empty());
    let reads = host.reads.len();
    assert!(key_of(&mut host, APP, "carol", APP).unremembered);
    let next = host.item(query);
    assert_eq!(
        changed.field(&next.answer, "changedKeys"),
        json!({"keys": [], "more": false, "full": [APP]})
    );
    assert_eq!(host.reads.len(), reads + 1);
}

// FAULT: another instance of the plugin (its memory is new) answers the
// list without the directory's word on a noted key, or reads a key more
// than once, or reads again for a second query; a read that fails is
// said as "no keys changed" instead of the reason; the failure does not
// heal on the press; the press reads with no query open.
#[test]
fn a_noted_key_whose_word_is_not_held_is_read_once_and_a_failed_read_is_the_fields_error_until_the_press(
) {
    let (a, b) = (published(0), published(1));
    // ONE INSTANCE notes the key and is gone, its memory with it; the device's tables stay.
    let store = {
        let (a, b) = (a.clone(), b.clone());
        std::thread::spawn(move || {
            let mut host = Host::start();
            bob_changed(&mut host, &a, &b);
            host.store
        })
        .join()
        .unwrap()
    };
    assert_eq!(store.len("ChangedKeyByNumber"), 1);
    let changed = Prepared::new(CHANGED);

    // ANOTHER INSTANCE: the row is in the table, the word is not held.
    let mut host = Host::start_on(store);
    host.chain.insert("bob".into(), b.clone());
    let reads = host.reads.len();
    // (The press with no query open reads nothing.)
    assert_eq!(host.refresh(), Ok(()));
    assert_eq!(host.reads.len(), reads);
    let query = host.watch(&changed);
    let first = host.item(query);
    assert_eq!(
        changed.field(&first.answer, "changedKeys"),
        list(json!([bob_row(&a, &b)]))
    );
    assert_eq!(host.words_read(), reads + 1);
    // A second query: the word is held now, nothing is read.
    let second = host.watch(&changed);
    let same = host.item(second);
    assert_eq!(
        changed.field(&same.answer, "changedKeys"),
        list(json!([bob_row(&a, &b)]))
    );
    assert_eq!(host.words_read(), reads + 1);
    host.withdraw(second);

    // THE PRESS reads every noted key now. The node cannot be read: the field is the reason.
    host.fail_reads = Some("lost: the node went away".into());
    assert_eq!(host.refresh(), Ok(()));
    assert_eq!(host.words_read(), reads + 2);
    let failed = host.item(query);
    assert_eq!(changed.field(&failed.answer, "changedKeys"), Value::Null);
    let why = changed.failure(&failed.answer).expect("a reason");
    assert!(why.contains("the node went away"), "{why}");
    // Nothing is read by itself after it.
    assert_eq!(host.words_read(), reads + 2);
    assert!(host.items(query).is_empty());
    // A query opened now reads the key once more, and says the same reason.
    let third = host.watch(&changed);
    let said = host.item(third);
    assert!(changed
        .failure(&said.answer)
        .is_some_and(|why| why.contains("the node went away")));
    assert_eq!(host.words_read(), reads + 3);
    assert!(host.items(query).is_empty());

    // THE PRESS, with the node back: read once, and both queries say the list again.
    host.fail_reads = None;
    assert_eq!(host.refresh(), Ok(()));
    assert_eq!(host.words_read(), reads + 4);
    for open in [query, third] {
        let healed = host.item(open);
        assert_eq!(changed.failure(&healed.answer), None);
        assert_eq!(
            changed.field(&healed.answer, "changedKeys"),
            list(json!([bob_row(&a, &b)]))
        );
    }
    assert_eq!(host.pauses, 0);
}

// FAULT: the press does not read the directory's word again (a key that
// is as remembered again stays listed until a plugin asks for it), or the
// one-shot call's finding is not what the open queries say.
#[test]
fn the_press_and_the_one_shot_call_read_every_noted_key_and_the_open_query_says_what_they_found() {
    let mut host = Host::start();
    let (a, b) = (published(0), published(1));
    bob_changed(&mut host, &a, &b);
    let changed = Prepared::new(CHANGED);
    let query = host.watch(&changed);
    host.item(query);

    // The directory holds the remembered key again; nobody on this device read that.
    host.chain.insert("bob".into(), a.clone());
    assert!(host.items(query).is_empty());
    let reads = host.words_read();
    assert_eq!(host.refresh(), Ok(()));
    assert_eq!(host.words_read(), reads + 1);
    let next = host.item(query);
    assert_eq!(changed.field(&next.answer, "changedKeys"), list(json!([])));

    // Changed again, found by a plugin, and then as remembered again: the one-shot call reads it, and the open
    // query says what it found.
    host.chain.insert("bob".into(), b.clone());
    key_of(&mut host, APP, "bob", APP);
    host.item(query);
    host.chain.insert("bob".into(), a.clone());
    let one_shot: ChangedKeys = host.call(PANEL, "changed_keys", ()).unwrap();
    assert!(one_shot.keys.is_empty());
    let next = host.item(query);
    assert_eq!(changed.field(&next.answer, "changedKeys"), list(json!([])));
}

// FAULT: an event that names the signed-in account does not make the
// directory be read, or makes it be read more than once (once for each
// event of the block), or not at the event's block; the answer read is
// not said; an event of another account, or the same record from another
// service, makes it be read; a block with no event does.
#[test]
fn an_event_that_names_the_account_is_one_read_at_its_block_and_one_new_answer_and_nothing_else_reads(
) {
    let mut host = Host::start();
    host.node_has(40, &[("notes", 1)]);
    let published = Prepared::new(PUBLISHED);
    let query = host.watch(&published);
    let first = host.item(query);
    assert_eq!(
        published.field(&first.answer, "publishedKeys"),
        json!({"rows": [{"app": "notes", "kind": 1}], "more": false})
    );
    assert_eq!((first.block, first.followed), (40, true));
    assert_eq!(host.reads, vec![]);

    // Blocks with nothing of the directory's: nothing is read, nothing is said.
    for block in 42..45 {
        host.block(block, vec![]);
    }
    // Another account's key (an event this account would not be sent; if it were): nothing.
    host.block(45, vec![key_published("bob", "chat", 2, true)]);
    // The same record, emitted by another service: nothing.
    host.block(
        46,
        vec![key_published_by("roles", "alice", "chat", 2, true)],
    );
    assert_eq!(host.reads, vec![]);
    assert!(host.items(query).is_empty());

    // THE ACCOUNT'S OWN: a key removed and another published in one block. One read, at that block.
    host.node_has(47, &[("chat", 2), ("notes", 2)]);
    host.block(
        47,
        vec![
            key_published("alice", "notes", 1, false),
            key_published("alice", "notes", 2, true),
            key_published("alice", "chat", 2, true),
        ],
    );
    assert_eq!(
        host.reads,
        vec![Read {
            query: OWN.to_string(),
            at_least: Some(47)
        }]
    );
    let next = host.item(query);
    assert_eq!(
        published.field(&next.answer, "publishedKeys"),
        json!({"rows": [{"app": "chat", "kind": 2}, {"app": "notes", "kind": 2}], "more": false})
    );
    assert_eq!((next.block, next.followed), (47, true));
    // Nothing is read between events.
    for block in 48..51 {
        host.block(block, vec![]);
    }
    assert_eq!(host.reads.len(), 1);
    assert!(host.items(query).is_empty());

    // THE ACCOUNT'S OWN ROW (kind 3, no app) and ITS ROOTS (kind 4), each said by the directory: one read each,
    // and the rows as the directory has them. That there are more keys than listed is the directory's word.
    host.node_has(51, &[("", 3), ("chat", 2), ("notes", 2)]);
    host.block(51, vec![own_row_published("alice", 3, true)]);
    let next = host.item(query);
    assert_eq!(
        published.field(&next.answer, "publishedKeys"),
        json!({"rows": [{"app": "", "kind": 3}, {"app": "chat", "kind": 2}, {"app": "notes", "kind": 2}], "more": false})
    );
    host.node_has(52, &[("", 3), ("", 4), ("chat", 2), ("notes", 2)]);
    host.own_more = true;
    host.block(52, vec![own_row_published("alice", 4, true)]);
    let next = host.item(query);
    assert_eq!(
        published.field(&next.answer, "publishedKeys"),
        json!({"rows": [{"app": "", "kind": 3}, {"app": "", "kind": 4}, {"app": "chat", "kind": 2}, {"app": "notes", "kind": 2}], "more": true})
    );
    // Another account's own row: nothing.
    host.block(53, vec![own_row_published("bob", 3, false)]);
    assert!(host.items(query).is_empty());
    assert_eq!(host.own_reads(), vec![Some(47), Some(51), Some(52)]);
    assert_eq!(
        (host.subscriptions.len(), host.pauses, host.words_read()),
        (1, 0, 0)
    );
}

// FAULT: a signed-in account whose NAME IS HASHED is not found among the
// events (an event names an account by its number, which for such a name
// is not its letters): its own event makes no read; or an event of
// another account makes one.
#[test]
fn an_event_that_names_a_user_whose_name_is_hashed_is_one_read_and_anothers_is_none() {
    let mut host = Host::start_as(NAME);
    host.node_has(40, &[("notes", 1)]);
    let published = Prepared::new(PUBLISHED);
    let query = host.watch(&published);
    host.item(query);
    // ANOTHER ACCOUNT'S KEY, one with a readable name and one whose name is hashed too.
    host.block(45, vec![key_published("bob", "chat", 2, true)]);
    host.block(
        46,
        vec![key_published("a-very-long-account-name", "chat", 2, true)],
    );
    // THE USER'S OWN.
    host.node_has(47, &[("chat", 2), ("notes", 1)]);
    host.block(47, vec![key_published(NAME, "chat", 2, true)]);
    // ONE READ IN ALL, AT THE BLOCK OF THE USER'S OWN EVENT. (The first member is what the case stands on: the
    // user's name is a hashed one.)
    assert_eq!(
        (account(NAME).is_hashed(), host.reads),
        (
            true,
            vec![Read {
                query: OWN.to_string(),
                at_least: Some(47)
            }]
        )
    );
}

// FAULT: an answer of an earlier block (a node that is behind) replaces
// what is held of a later one.
#[test]
fn an_answer_of_an_earlier_block_does_not_replace_what_is_held() {
    let mut host = Host::start();
    host.node_has(40, &[("notes", 1)]);
    let published = Prepared::new(PUBLISHED);
    let query = host.watch(&published);
    host.item(query);
    host.node_has(47, &[("chat", 2), ("notes", 1)]);
    host.block(47, vec![key_published("alice", "chat", 2, true)]);
    let held = host.item(query);
    assert_eq!(held.block, 47);

    // The next read is answered by a node that is behind: as of block 44, without the key.
    host.behind = Some((44, vec![("notes".to_string(), 1)]));
    host.block(48, vec![key_published("alice", "chat", 2, true)]);
    assert_eq!(host.own_reads(), vec![Some(47), Some(48)]);
    assert!(host.items(query).is_empty());
    // (What is held is what a query opened now is answered.)
    let other = host.watch(&published);
    let said = host.item(other);
    assert_eq!(
        published.field(&said.answer, "publishedKeys"),
        json!({"rows": [{"app": "chat", "kind": 2}, {"app": "notes", "kind": 1}], "more": false})
    );
    assert_eq!(said.block, 47);
}

// FAULT: a read that fails leaves the rows of before as if they were
// current, or is said as an empty list; the reason is not the host's; the
// directory is read again by itself; an event, the press, or a query that
// is opened does not read again; a refusal of the directory is not its
// own sentence.
#[test]
fn a_failed_read_is_the_fields_error_until_an_event_the_press_or_a_new_query_reads_again() {
    let mut host = Host::start();
    host.node_has(40, &[("notes", 1)]);
    let published = Prepared::new(PUBLISHED);
    let query = host.watch(&published);
    host.item(query);
    let rows = json!({"rows": [{"app": "notes", "kind": 1}], "more": false});

    host.fail_reads = Some("lost: the node went away".into());
    host.block(42, vec![key_published("alice", "chat", 2, true)]);
    let failed = host.item(query);
    assert_eq!(
        published.field(&failed.answer, "publishedKeys"),
        Value::Null
    );
    let why = published.failure(&failed.answer).expect("a reason");
    assert!(why.contains("the node went away"), "{why}");
    // Not read again by itself.
    for block in 43..46 {
        host.block(block, vec![]);
    }
    assert_eq!(host.own_reads(), vec![Some(42)]);
    assert!(host.items(query).is_empty());

    // AN EVENT reads again.
    host.fail_reads = None;
    host.block(46, vec![key_published("alice", "chat", 2, false)]);
    assert_eq!(host.own_reads(), vec![Some(42), Some(46)]);
    let healed = host.item(query);
    assert_eq!(published.failure(&healed.answer), None);
    assert_eq!(published.field(&healed.answer, "publishedKeys"), rows);

    // THE DIRECTORY REFUSES: its own sentence. THE PRESS reads again, once, now.
    host.refusal = Some("permission denied: the key roots are read by a signed-in account".into());
    host.block(47, vec![key_published("alice", "chat", 2, true)]);
    let refused = host.item(query);
    assert_eq!(
        published.failure(&refused.answer).as_deref(),
        Some("permission denied: the key roots are read by a signed-in account")
    );
    host.refusal = None;
    assert_eq!(host.refresh(), Ok(()));
    assert_eq!(host.own_reads(), vec![Some(42), Some(46), Some(47), None]);
    let healed = host.item(query);
    assert_eq!(published.field(&healed.answer, "publishedKeys"), rows);

    // A QUERY THAT IS OPENED while the last read is a failure reads again, once.
    host.fail_reads = Some("lost: the node went away".into());
    host.block(48, vec![key_published("alice", "chat", 2, true)]);
    host.item(query);
    host.fail_reads = None;
    let reads = host.own_reads().len();
    let other = host.watch(&published);
    let said = host.item(other);
    assert_eq!(published.field(&said.answer, "publishedKeys"), rows);
    assert_eq!(host.own_reads().len(), reads + 1);
    assert_eq!(host.own_reads().last(), Some(&None));
    let healed = host.item(query);
    assert_eq!(published.field(&healed.answer, "publishedKeys"), rows);
    assert_eq!(host.pauses, 0);
}

// FAULT: a node that sends no events is said as followed; the rows it
// answered are not said; the directory is read again and again while it
// is not followed; a query opened then does not read once; following
// that begins is not said.
#[test]
fn a_node_that_sends_no_events_is_answered_once_and_said_as_not_followed() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node_has(40, &[("notes", 1)]);
    let published = Prepared::new(PUBLISHED);
    let rows = json!({"rows": [{"app": "notes", "kind": 1}], "more": false});
    let query = host.watch(&published);
    assert!(host.items(query).is_empty());
    // The node is full: it answers the subscription's query and ends it.
    host.answer_subscription();
    let first = host.item(query);
    assert_eq!(published.field(&first.answer, "publishedKeys"), rows);
    assert!(first.followed);
    host.end_subscription("no-place");
    let marked = host.item(query);
    assert_eq!(published.field(&marked.answer, "publishedKeys"), rows);
    assert!(!marked.followed);
    // The plugin subscribed again at once, with no pause and no read; the same again says nothing new.
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    host.answer_subscription();
    host.end_subscription("no-place");
    assert!(host.items(query).is_empty());
    assert_eq!((host.subscriptions.len(), host.own_reads()), (3, vec![]));

    // A query opened while not followed reads once, now.
    host.node_has(44, &[("chat", 2), ("notes", 1)]);
    let other = host.watch(&published);
    assert_eq!(host.own_reads(), vec![None]);
    let said = host.item(other);
    assert_eq!(
        published.field(&said.answer, "publishedKeys"),
        json!({"rows": [{"app": "chat", "kind": 2}, {"app": "notes", "kind": 1}], "more": false})
    );
    assert!(!said.followed);
    host.item(query);

    // The node has a place again: its answer, then its next block. Followed, and said so; nothing more is read.
    host.answer_subscription();
    host.block(45, vec![]);
    let followed = host.item(query);
    assert!(followed.followed);
    assert_eq!(host.own_reads(), vec![None]);
}

// FAULT: the rows are kept, or the subscription, after the last query
// that selects the published keys is let go of: a query opened later
// would be answered what was held, not what the directory has.
#[test]
fn with_no_query_of_the_published_keys_open_nothing_is_held_and_nothing_is_followed() {
    let mut host = Host::start();
    host.node_has(40, &[("notes", 1)]);
    let published = Prepared::new(PUBLISHED);
    let query = host.watch(&published);
    host.item(query);
    host.withdraw(query);
    // The directory's event comes on the subscription that is still there: nothing is read for nobody.
    host.node_has(47, &[("chat", 2)]);
    host.block(47, vec![key_published("alice", "chat", 2, true)]);
    assert_eq!(host.reads, vec![]);
    // A query opened now: a new subscription, and its answer.
    let again = host.watch(&published);
    let said = host.item(again);
    assert_eq!(
        published.field(&said.answer, "publishedKeys"),
        json!({"rows": [{"app": "chat", "kind": 2}], "more": false})
    );
    assert_eq!((host.subscriptions.len(), said.block), (2, 47));
    assert_eq!(host.reads, vec![]);
}

// FAULT: an app's plugin, an app's view, or another app opens a live
// query of the directory's plugin or presses its refresh.
#[test]
fn only_the_directorys_own_view_opens_a_live_query_or_presses_refresh() {
    let mut host = Host::start();
    let (a, b) = (published(0), published(1));
    bob_changed(&mut host, &a, &b);
    host.node_has(40, &[("notes", 1)]);
    let both = Prepared::new(BOTH);
    let reads = host.reads.len();
    for from in [APP, "notes/view", "chat", "home/view", "key-roots"] {
        let query = host.open(from, &both);
        assert!(host.items(query).is_empty(), "{from}");
        let why = host.ended(query).expect("refused");
        assert!(
            why.contains("only the account's own panel"),
            "{from}: {why}"
        );
        let refused = host.press_refresh(from);
        assert!(
            refused.is_err_and(|why| why.contains("only the account's own panel")),
            "{from}"
        );
    }
    // Nothing was read or subscribed to for any of them.
    assert_eq!((host.reads.len(), host.subscriptions.len()), (reads, 0));
    let query = host.watch(&both);
    assert_eq!(both.failure(&host.item(query).answer), None);
}

// FAULT: with nobody signed in a field is answered (an empty list), the
// directory is read or subscribed to, or the press is taken.
#[test]
fn with_nobody_signed_in_both_fields_say_so_and_nothing_is_asked() {
    let mut host = Host::start_as("");
    let both = Prepared::new(BOTH);
    let query = host.watch(&both);
    let first = host.item(query);
    let answer = both.read(&first.answer);
    assert_eq!(answer["data"]["changedKeys"], Value::Null);
    assert_eq!(answer["data"]["publishedKeys"], Value::Null);
    let reasons: Vec<&str> = answer["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| error["message"].as_str().unwrap())
        .collect();
    assert_eq!(reasons, vec!["not-signed-in", "not-signed-in"]);
    let refused = host.refresh().unwrap_err();
    assert!(refused.starts_with("not-signed-in"), "{refused}");
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 0));
}

// FAULT: an answer of the directory that is not one, or a row that is
// not a key (an app key with no app, a row of the account's own with an
// app, a kind that is none), is said as rows; `more` is not the
// directory's word.
#[test]
fn an_answer_that_is_not_the_directorys_is_a_failure_and_never_rows() {
    use key_roots_client_plugin::picture::rows_of;
    let said = |rows: &str, more: bool| {
        rows_of(
            format!(r#"{{"data":{{"myPublishedKeys":{{"rows":{rows},"more":{more}}}}}}}"#)
                .as_bytes(),
        )
    };
    let good = said(
        r#"[{"app":"","kind":3},{"app":"","kind":4},{"app":"chat","kind":2},{"app":"notes","kind":1}]"#,
        false,
    )
    .unwrap();
    assert_eq!(
        good.rows
            .iter()
            .map(|row| (row.app.as_str(), row.kind))
            .collect::<Vec<_>>(),
        vec![("", 3), ("", 4), ("chat", 2), ("notes", 1)]
    );
    assert!(!good.more);
    let none = said("[]", false).unwrap();
    assert!(none.rows.is_empty() && !none.more);
    // `more` is the directory's word, whatever the number of rows.
    assert!(said(r#"[{"app":"chat","kind":2}]"#, true).unwrap().more);
    for bad in [
        r#"[{"app":"","kind":1}]"#,
        r#"[{"app":"","kind":2}]"#,
        r#"[{"app":"chat","kind":3}]"#,
        r#"[{"app":"chat","kind":4}]"#,
        r#"[{"app":"Not A Name","kind":1}]"#,
        r#"[{"app":"chat","kind":0}]"#,
        r#"[{"app":"","kind":0}]"#,
        r#"[{"app":"chat","kind":5}]"#,
        r#"[{"app":"chat","kind":257}]"#,
        r#"[{"app":"chat"}]"#,
    ] {
        assert!(said(bad, false).is_err(), "{bad}");
    }
    for bad in [
        "",
        "{}",
        r#"{"data":{}}"#,
        r#"{"data":{"myPublishedKeys":{"rows":[]}}}"#,
        r#"{"data":{"myPublishedKeys":[]}}"#,
    ] {
        assert!(rows_of(bad.as_bytes()).is_err(), "{bad}");
    }
}
