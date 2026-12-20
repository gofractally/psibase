//! What Mail's views read live (`live`), and `check`: when the plugin
//! reads, when it does not, and what each open query is told.
//!
//! The letters are written by the tests' own pen (`common::pen`): each
//! says the time and has the id the test gives it, so every expected
//! answer is written out here by hand. The plugin's reads are counted by
//! what the played world was asked (`reads`: the service's notices, once
//! for a read of the inbox; `vault <user>`: one ask of the vault a read).

mod common;

use common::pen::{casts, file_for, hex, id, letter, put, reads, Cast, THEN_MS};
use common::{Prepared, World};
use psibase_client_plugin::badge::Badge;
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};

const INBOX: &str = "query { inbox { letters { id from to subject firstLine timeMs inReplyTo unread pending } unopened readMs } }";
const SENT: &str = "query { sent { letters { to subject pending } readMs } }";
const LETTER: &str = "query($id: String!) { letter(id: $id) { row { id subject unread } body } }";

/// The page's own queries, as its build prepares them.
const PAGE_INBOX: &str = include_str!("../../ui/src/queries/inbox.graphql");
const PAGE_SENT: &str = include_str!("../../ui/src/queries/sent.graphql");
const PAGE_LETTER: &str = include_str!("../../ui/src/queries/letter.graphql");

/// The requests' bytes and some answers are kept beside the page's tests
/// (`ui/src/fixtures/`, written again with `PSIO_WRITE_FIXTURES=1`), which
/// make the same requests and read these very answers.
fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// The device's clock when the tests read: 1 January 2024, 00:00:00 UTC, in milliseconds.
const NOW: u64 = 1_704_067_200_000;

fn one() -> Vec<u8> {
    id([0, 0, 0x10], 1)
}
fn two() -> Vec<u8> {
    id([0, 0, 0x20], 2)
}

/// A letter's row as `INBOX` selects it, written out.
fn row(c: &Cast, id: &[u8], time_ms: u64, subject: &str, unread: bool) -> Value {
    json!({
        "id": hex(id), "from": c.alice, "to": c.bob, "subject": subject,
        "firstLine": format!("The body of {subject}."), "timeMs": time_ms,
        "inReplyTo": "", "unread": unread, "pending": false,
    })
}

/// alice has written "One" to bob; a module as new, bob signed in, the clock at NOW.
fn bob_with_one(c: &Cast) -> World {
    let mut world = World::with(&[c.alice, c.bob, c.carol]);
    put(
        &mut world,
        c.alice,
        c.bob,
        &[letter(c.alice, c.bob, one(), THEN_MS, "One")],
    );
    world.fresh(c.bob);
    broker::set_now(NOW);
    world
}

fn check(world: &mut World, user: &str) -> Result<Vec<u8>, String> {
    world.again(user, "check", psio::to_pssz(&()))
}

/// How often `user`'s vault was asked about boxes (not the store's own opening, once a start).
fn vault_asks(world: &World, user: &str) -> usize {
    common::pen::box_asks(world, user)
}

/// How often `user`'s vault was asked to open the account's own copies (its plain key, kind 1): once
/// for a read of the letters sent that finds any.
fn own_copy_asks(world: &World, user: &str) -> usize {
    world.count(&format!("vault {user} 1 "))
}

#[test]
fn a_folder_is_read_once_when_a_query_that_selects_it_is_opened() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let inbox = Prepared::new(INBOX);
        let first = world.open(c.bob, inbox.request("{}"));
        let item = world.item(c.bob, first);
        // (A letter is no row of the chain, nothing is pending, and nothing tells of a new letter.)
        assert_eq!((item.block, item.pending, item.followed), (0, false, false));
        let whole = json!({"data": {"inbox": {
            "letters": [row(&c, &one(), THEN_MS, "One", true)], "unopened": 0, "readMs": NOW,
        }}});
        assert_eq!(inbox.read(&item.answer), whole);
        assert_eq!((reads(&world), vault_asks(&world, c.bob)), (1, 1));
        assert_eq!(world.count("tx") + world.count("write"), 0);
        // A SECOND VIEW's query, a letter's own query and the badge: answered from what is held.
        let second = world.open(c.bob, inbox.request("{}"));
        assert_eq!(inbox.read(&world.item(c.bob, second).answer), whole);
        let text = Prepared::new(LETTER);
        let third = world.open(c.bob, text.request(&json!({"id": hex(&one())}).to_string()));
        assert_eq!(
            text.read(&world.item(c.bob, third).answer),
            json!({"data": {"letter": {
                "row": {"id": hex(&one()), "subject": "One", "unread": true},
                "body": "The body of One.",
            }}})
        );
        let badge: Badge =
            psio::from_pssz(&world.again(c.bob, "badge", psio::to_pssz(&())).unwrap()).unwrap();
        assert_eq!(badge.count, 1);
        assert_eq!((reads(&world), vault_asks(&world, c.bob)), (1, 1));
        // The first query was told nothing more.
        assert!(world.items(c.bob, first).is_empty());
    }
}

#[test]
fn a_letters_own_query_reads_the_inbox_where_it_is_not_held() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let text = Prepared::new(LETTER);
        let asked = world.open(c.bob, text.request(&json!({"id": hex(&one())}).to_string()));
        assert_eq!(
            text.read(&world.item(c.bob, asked).answer)["data"]["letter"]["body"],
            "The body of One."
        );
        assert_eq!(reads(&world), 1);
        // A letter nobody wrote: null, and nothing is read for it.
        let none = world.open(c.bob, text.request(&json!({"id": hex(&two())}).to_string()));
        assert_eq!(
            text.read(&world.item(c.bob, none).answer),
            json!({"data": {"letter": null}})
        );
        assert_eq!(reads(&world), 1);
    }
}

#[test]
fn a_letter_opened_is_said_to_every_open_query_and_the_badge_with_no_read() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let (inbox, text) = (Prepared::new(INBOX), Prepared::new(LETTER));
        let lists = [
            world.open(c.bob, inbox.request("{}")),
            world.open(c.bob, inbox.request("{}")),
        ];
        let one_letter = world.open(c.bob, text.request(&json!({"id": hex(&one())}).to_string()));
        for list in lists {
            world.item(c.bob, list);
        }
        world.item(c.bob, one_letter);
        world.log.clear();
        world
            .again(c.bob, "mark_read", psio::to_pssz(&(hex(&one()),)))
            .unwrap();
        for list in lists {
            assert_eq!(
                inbox.read(&world.item(c.bob, list).answer)["data"]["inbox"]["letters"],
                json!([row(&c, &one(), THEN_MS, "One", false)])
            );
        }
        assert_eq!(
            text.read(&world.item(c.bob, one_letter).answer)["data"]["letter"]["row"]["unread"],
            false
        );
        // Nothing was read for it: not the service, not a file's box by the vault.
        assert_eq!((reads(&world), vault_asks(&world, c.bob)), (0, 0));
        // The badge: one letter waited when the query read, none now.
        assert_eq!(world.raised.len(), 2);
        assert_eq!(world.raised[0].count, 1);
        assert_eq!(world.raised[1], Badge::default());
        // Opened again: the same answer is not said twice.
        world
            .again(c.bob, "mark_read", psio::to_pssz(&(hex(&one()),)))
            .unwrap();
        assert!(world.items(c.bob, lists[0]).is_empty());
    }
}

#[test]
fn nothing_is_read_as_time_passes_and_check_reads() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        // (bob wrote a letter once: a read of his letters sent would ask his vault to open his own copy.)
        put(
            &mut world,
            c.bob,
            c.carol,
            &[letter(c.bob, c.carol, id([0, 0, 0x30], 3), THEN_MS, "Mine")],
        );
        let inbox = Prepared::new(INBOX);
        let open = world.open(c.bob, inbox.request("{}"));
        world.item(c.bob, open);
        // alice writes a second letter, a minute after the first. Two minutes pass on the device.
        put(
            &mut world,
            c.alice,
            c.bob,
            &[
                letter(c.alice, c.bob, one(), THEN_MS, "One"),
                letter(c.alice, c.bob, two(), THEN_MS + 60_000, "Two"),
            ],
        );
        broker::set_now(NOW + 120_000);
        assert!(world.items(c.bob, open).is_empty());
        assert_eq!(reads(&world), 1);
        // THE VIEW SAYS SO: read now. The newest first, as of the device's clock now.
        check(&mut world, c.bob).unwrap();
        assert_eq!(
            inbox.read(&world.item(c.bob, open).answer),
            json!({"data": {"inbox": {
                "letters": [
                    row(&c, &two(), THEN_MS + 60_000, "Two", true),
                    row(&c, &one(), THEN_MS, "One", true),
                ],
                "unopened": 0, "readMs": NOW + 120_000,
            }}})
        );
        assert_eq!((reads(&world), vault_asks(&world, c.bob)), (2, 2));
        // The letters sent were never selected: a check reads no folder nobody asked for.
        assert_eq!(own_copy_asks(&world, c.bob), 0);
    }
}

#[test]
fn a_check_while_a_read_is_under_way_starts_no_second_read() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let inbox = Prepared::new(INBOX);
        // The query's read is asked of the world and not answered yet.
        world.hold = true;
        let open = world.open(c.bob, inbox.request("{}"));
        let checks = [
            world.start(c.bob, "check", psio::to_pssz(&())),
            world.start(c.bob, "check", psio::to_pssz(&())),
        ];
        assert!(world.answered(c.bob, checks[0]).is_none());
        assert!(world.items(c.bob, open).is_empty());
        world.release(c.bob);
        // ONE READ served the query and both checks.
        assert_eq!((reads(&world), vault_asks(&world, c.bob)), (1, 1));
        for asked in checks {
            assert_eq!(world.answered(c.bob, asked), Some(Ok(Vec::new())));
        }
        assert_eq!(
            inbox.read(&world.item(c.bob, open).answer)["data"]["inbox"]["letters"],
            json!([row(&c, &one(), THEN_MS, "One", true)])
        );
    }
}

#[test]
fn a_query_let_go_of_in_the_middle_of_its_read_leaves_no_read_under_way() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let inbox = Prepared::new(INBOX);
        world.hold = true;
        let gone = world.open(c.bob, inbox.request("{}"));
        // The view goes away before the world answered; what was asked is never answered.
        world.withdraw(c.bob, gone);
        world.kept.clear();
        world.hold = false;
        // Whoever reads next reads: nothing waits for a read that will not end.
        assert_eq!(check(&mut world, c.bob), Ok(Vec::new()));
        let open = world.open(c.bob, inbox.request("{}"));
        assert_eq!(
            inbox.read(&world.item(c.bob, open).answer)["data"]["inbox"]["letters"],
            json!([row(&c, &one(), THEN_MS, "One", true)])
        );
        assert!(world.items(c.bob, gone).is_empty());
    }
}

#[test]
fn with_the_vault_locked_the_inbox_says_so_and_is_read_when_a_view_says() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let inbox = Prepared::new(INBOX);
        world.vault_locked = true;
        let open = world.open(c.bob, inbox.request("{}"));
        let said = inbox.read(&world.item(c.bob, open).answer);
        assert_eq!(said["data"], json!({"inbox": null}));
        assert_eq!(said["errors"][0]["message"], "vault-locked");
        // A check then fails, and the query is told nothing new.
        let failed = check(&mut world, c.bob).unwrap_err();
        assert!(failed.contains("the vault is locked"), "{failed}");
        assert!(world.items(c.bob, open).is_empty());
        // THE VAULT IS UNLOCKED: nothing says so to the plugin, and nothing is read by itself.
        world.vault_locked = false;
        let before = reads(&world);
        assert!(world.items(c.bob, open).is_empty());
        assert_eq!(reads(&world), before);
        // A query opened now reads again what could not be read, and both are told.
        let second = world.open(c.bob, inbox.request("{}"));
        for asked in [open, second] {
            assert_eq!(
                inbox.read(&world.item(c.bob, asked).answer)["data"]["inbox"]["letters"],
                json!([row(&c, &one(), THEN_MS, "One", true)])
            );
        }
        assert_eq!(reads(&world), before + 1);
    }
}

#[test]
fn a_read_that_fails_leaves_the_inbox_that_was_held() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let inbox = Prepared::new(INBOX);
        let open = world.open(c.bob, inbox.request("{}"));
        world.item(c.bob, open);
        // (A second letter is there, which the device does not know: reading it needs the vault.)
        put(
            &mut world,
            c.alice,
            c.bob,
            &[
                letter(c.alice, c.bob, one(), THEN_MS, "One"),
                letter(c.alice, c.bob, id([0, 0, 0x20], 2), THEN_MS + 1, "Two"),
            ],
        );
        world.vault_locked = true;
        assert!(check(&mut world, c.bob).is_err());
        // What was read before still stands, with the time it was read: nothing is said again.
        assert!(world.items(c.bob, open).is_empty());
        let second = world.open(c.bob, inbox.request("{}"));
        assert_eq!(
            inbox.read(&world.item(c.bob, second).answer)["data"]["inbox"],
            json!({"letters": [row(&c, &one(), THEN_MS, "One", true)], "unopened": 0, "readMs": NOW})
        );
    }
}

#[test]
fn a_letter_sent_is_among_the_letters_sent_with_no_read() {
    for c in casts() {
        let mut world = World::with(&[c.alice, c.bob, c.carol]);
        world.fresh(c.bob);
        broker::set_now(NOW);
        let sent = Prepared::new(SENT);
        let open = world.open(c.bob, sent.request("{}"));
        assert_eq!(
            sent.read(&world.item(c.bob, open).answer),
            json!({"data": {"sent": {"letters": [], "readMs": NOW}}})
        );
        let answer = world.again(
            c.bob,
            "send",
            psio::to_pssz(&(
                c.alice.to_string(),
                "Hello".to_string(),
                "A line.".to_string(),
                String::new(),
            )),
        );
        let answer: mail_client_plugin::api::Sent = psio::from_pssz(&answer.unwrap()).unwrap();
        assert_eq!(answer.state, mail_client_plugin::api::sent::SENT);
        // Told twice: while it was being sent (marked), and stored.
        let told: Vec<Value> = world
            .items(c.bob, open)
            .iter()
            .map(|item| sent.read(&item.answer)["data"]["sent"]["letters"].clone())
            .collect();
        assert_eq!(
            told,
            [
                json!([{"to": c.alice, "subject": "Hello", "pending": true}]),
                json!([{"to": c.alice, "subject": "Hello", "pending": false}]),
            ]
        );
        // The letter was not read back: the vault was never asked to open bob's own copy.
        assert_eq!(own_copy_asks(&world, c.bob), 0);
        // A check reads the folder that is held: the lists of bob's own folders, and NOTHING ELSE. The
        // letter is on the device since it was stored: no part is fetched for it and the vault is not
        // asked to open it.
        let (lists, fetched) = (world.count("files list to"), world.fetched.len());
        check(&mut world, c.bob).unwrap();
        assert_eq!(own_copy_asks(&world, c.bob), 0);
        assert_eq!(world.fetched.len(), fetched);
        assert_eq!(world.count("files list to") - lists, 2);
        assert!(world.items(c.bob, open).is_empty());
    }
}

#[test]
fn another_account_is_told_nothing_of_the_one_before() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        put(
            &mut world,
            c.alice,
            c.carol,
            &[letter(c.alice, c.carol, two(), THEN_MS, "For carol")],
        );
        let inbox = Prepared::new(INBOX);
        let open = world.open(c.bob, inbox.request("{}"));
        world.item(c.bob, open);
        // carol signs in to the same module. Whatever the open query is told now is hers.
        world.sign_in(c.carol);
        for item in world.items(c.carol, open) {
            let said = inbox.read(&item.answer).to_string();
            assert!(!said.contains("\"One\""), "{said}");
        }
        let hers = world.open(c.carol, inbox.request("{}"));
        let said = inbox.read(&world.item(c.carol, hers).answer);
        assert_eq!(said["data"]["inbox"]["letters"][0]["subject"], "For carol");
        assert_eq!(
            said["data"]["inbox"]["letters"].as_array().unwrap().len(),
            1
        );
        // bob again: what was held of him went when carol signed in, so the query that is still open
        // has his inbox read again, once, and says it.
        let before = reads(&world);
        world.sign_in(c.bob);
        let said = inbox.read(&world.items(c.bob, open).pop().expect("an answer").answer);
        assert_eq!(
            said["data"]["inbox"]["letters"],
            json!([row(&c, &one(), THEN_MS, "One", true)])
        );
        assert_eq!(reads(&world), before + 1, "read again for bob");
    }
}

#[test]
fn the_account_is_one_by_its_number_however_the_host_writes_it() {
    // (A name that fits its number is that number's only text; a hashed account has two: the name
    // somebody typed and the `#` text of its number. The cast with a hashed reader is the one this bites.)
    let mut two_texts = 0;
    for c in casts() {
        let mut world = bob_with_one(&c);
        let inbox = Prepared::new(INBOX);
        let open = world.open(c.bob, inbox.request("{}"));
        world.item(c.bob, open);
        // The host names the same account by the text of its number: nothing is another account's by that.
        let number = psibase_client_plugin::names::AccountNumber::from_text(c.bob).unwrap();
        let written = number.text();
        two_texts += usize::from(written != c.bob);
        world.sign_in(&written);
        let badge: Badge =
            psio::from_pssz(&world.again(c.bob, "badge", psio::to_pssz(&())).unwrap()).unwrap();
        // What was held of the account is still held: answered from it, and nothing was read.
        assert_eq!(badge.count, 1);
        assert_eq!(reads(&world), 1);
        assert!(world.items(c.bob, open).is_empty());
    }
    assert_eq!(two_texts, 1, "one cast's reader is written two ways");
}

#[test]
fn a_list_carries_a_letters_first_line_and_its_own_query_the_text() {
    for c in casts() {
        let mut world = World::with(&[c.alice, c.bob, c.carol]);
        let mut long = letter(c.alice, c.bob, one(), THEN_MS, "Long");
        long.body = "The first line.\nThe second line.".into();
        put(&mut world, c.alice, c.bob, &[long]);
        // In carol's file for bob: a letter sealed to alice's key, which bob's vault opens nothing of.
        put(
            &mut world,
            c.carol,
            c.alice,
            &[letter(c.carol, c.alice, two(), THEN_MS, "Not for bob")],
        );
        let stray = world
            .files
            .remove(&(c.carol.to_string(), file_for(c.alice)))
            .unwrap();
        world
            .files
            .insert((c.carol.to_string(), file_for(c.bob)), stray);
        world
            .notices
            .insert((c.bob.to_string(), c.carol.to_string()));
        world.fresh(c.bob);
        let (inbox, text) = (Prepared::new(INBOX), Prepared::new(LETTER));
        let open = world.open(c.bob, inbox.request("{}"));
        let said = inbox.read(&world.item(c.bob, open).answer);
        // One letter opened, one that is there and could not be.
        assert_eq!(said["data"]["inbox"]["unopened"], 1);
        assert_eq!(
            said["data"]["inbox"]["letters"],
            json!([{
                "id": hex(&one()), "from": c.alice, "to": c.bob, "subject": "Long",
                "firstLine": "The first line.", "timeMs": THEN_MS, "inReplyTo": "",
                "unread": true, "pending": false,
            }])
        );
        let open = world.open(c.bob, text.request(&json!({"id": hex(&one())}).to_string()));
        assert_eq!(
            text.read(&world.item(c.bob, open).answer)["data"]["letter"]["body"],
            "The first line.\nThe second line."
        );
    }
}

const BOTH: &str = "query { inbox { unopened } sent { letters { subject } } }";
const SENT_IDS: &str = "query { sent { letters { id pending } } }";

#[test]
fn a_folder_another_query_read_meanwhile_is_not_read_a_second_time() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        // (bob wrote a letter once: each read of his letters sent asks his vault to open his own copy.)
        put(
            &mut world,
            c.bob,
            c.carol,
            &[letter(c.bob, c.carol, id([0, 0, 0x30], 3), THEN_MS, "Mine")],
        );
        let (both, sent) = (Prepared::new(BOTH), Prepared::new(SENT));
        // ONE QUERY selects both folders; the service's answer to its read of the inbox is held back.
        world.hold = true;
        world.hold_only = Some("query");
        let first = world.open(c.bob, both.request("{}"));
        assert!(world.items(c.bob, first).is_empty());
        // ANOTHER selects the letters sent, and is answered: they are read, once.
        let second = world.open(c.bob, sent.request("{}"));
        assert_eq!(
            sent.read(&world.item(c.bob, second).answer)["data"]["sent"]["letters"],
            json!([{"to": c.carol, "subject": "Mine", "pending": false}])
        );
        assert_eq!(own_copy_asks(&world, c.bob), 1);
        // The inbox's read ends. The first query then finds the letters sent held: no second read of them.
        world.release(c.bob);
        assert_eq!(
            both.read(&world.item(c.bob, first).answer),
            json!({"data": {"inbox": {"unopened": 0}, "sent": {"letters": [{"subject": "Mine"}]}}})
        );
        assert_eq!(own_copy_asks(&world, c.bob), 1);
    }
}

fn send_hello(c: &Cast) -> Vec<u8> {
    psio::to_pssz(&(
        c.alice.to_string(),
        "Hello".to_string(),
        "A line.".to_string(),
        String::new(),
    ))
}

#[test]
fn a_letter_being_sent_is_shown_pending_until_it_is_stored() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let (inbox, sent, ids, text) = (
            Prepared::new(INBOX),
            Prepared::new(SENT),
            Prepared::new(SENT_IDS),
            Prepared::new(LETTER),
        );
        let list = world.open(c.bob, sent.request("{}"));
        let with_ids = world.open(c.bob, ids.request("{}"));
        let other = world.open(c.bob, inbox.request("{}"));
        for open in [list, with_ids, other] {
            assert!(!world.item(c.bob, open).pending);
        }
        // bob sends; the write of his file is not answered yet.
        world.hold = true;
        world.hold_only = Some("app_write");
        let sending = world.start(c.bob, "send", send_hello(&c));
        assert!(world.answered(c.bob, sending).is_none());
        // THE LETTERS SENT show it at once, marked, and the answer says it holds something pending.
        let item = world.item(c.bob, list);
        assert!(item.pending);
        assert_eq!(
            sent.read(&item.answer)["data"]["sent"]["letters"],
            json!([{"to": c.alice, "subject": "Hello", "pending": true}])
        );
        // Its own query has its text, marked the same.
        let item = world.item(c.bob, with_ids);
        let id = ids.read(&item.answer)["data"]["sent"]["letters"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(id.len(), 32);
        let one_letter = world.open(c.bob, text.request(&json!({"id": id}).to_string()));
        let item = world.item(c.bob, one_letter);
        assert!(item.pending);
        assert_eq!(text.read(&item.answer)["data"]["letter"]["body"], "A line.");
        // A query that shows none of it is told nothing.
        assert!(world.items(c.bob, other).is_empty());
        // STORED: the same letter, no longer marked; nothing was read back for it.
        world.release(c.bob);
        let answer: mail_client_plugin::api::Sent =
            psio::from_pssz(&world.answered(c.bob, sending).unwrap().unwrap()).unwrap();
        assert_eq!(
            (answer.state, answer.id),
            (mail_client_plugin::api::sent::SENT, id)
        );
        let item = world.item(c.bob, list);
        assert!(!item.pending);
        assert_eq!(
            sent.read(&item.answer)["data"]["sent"]["letters"],
            json!([{"to": c.alice, "subject": "Hello", "pending": false}])
        );
        assert!(!world.item(c.bob, one_letter).pending);
        assert_eq!(own_copy_asks(&world, c.bob), 0);
        assert!(world.items(c.bob, other).is_empty());
    }
}

#[test]
fn a_letter_that_could_not_be_stored_is_gone_from_the_letters_sent() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let sent = Prepared::new(SENT);
        let list = world.open(c.bob, sent.request("{}"));
        world.item(c.bob, list);
        world.hold = true;
        world.hold_only = Some("app_write");
        let sending = world.start(c.bob, "send", send_hello(&c));
        assert_eq!(
            sent.read(&world.item(c.bob, list).answer)["data"]["sent"]["letters"],
            json!([{"to": c.alice, "subject": "Hello", "pending": true}])
        );
        // Files refuses the write.
        world.fail_write = Some("no room".into());
        world.release(c.bob);
        let refused = world.answered(c.bob, sending).unwrap().unwrap_err();
        assert!(refused.contains("no room"), "{refused}");
        let item = world.item(c.bob, list);
        assert!(!item.pending);
        assert_eq!(
            sent.read(&item.answer)["data"]["sent"]["letters"],
            json!([])
        );
    }
}

#[test]
fn a_send_let_go_of_in_the_middle_leaves_nothing_pending() {
    for c in casts() {
        let mut world = bob_with_one(&c);
        let sent = Prepared::new(SENT);
        let list = world.open(c.bob, sent.request("{}"));
        world.item(c.bob, list);
        world.hold = true;
        world.hold_only = Some("app_write");
        let sending = world.start(c.bob, "send", send_hello(&c));
        assert!(world.item(c.bob, list).pending);
        // The view that sent it goes away before the write was answered; the write is never answered.
        world.withdraw(c.bob, sending);
        world.kept.clear();
        world.hold = false;
        let item = world.item(c.bob, list);
        assert!(!item.pending);
        assert_eq!(
            sent.read(&item.answer)["data"]["sent"]["letters"],
            json!([])
        );
    }
}

#[test]
fn nobody_signed_in_is_answered_so_and_nothing_is_read() {
    let mut world = World::with(&["alice", "bob"]);
    world.fresh("");
    let (inbox, sent, text) = (
        Prepared::new(INBOX),
        Prepared::new(SENT),
        Prepared::new(LETTER),
    );
    let open = world.open("", inbox.request("{}"));
    let said = inbox.read(&world.item("", open).answer);
    assert_eq!(said["data"], json!({"inbox": null}));
    assert_eq!(said["errors"][0]["message"], "not-signed-in");
    let open = world.open("", sent.request("{}"));
    let said = sent.read(&world.item("", open).answer);
    assert_eq!(said["errors"][0]["message"], "not-signed-in");
    let open = world.open("", text.request(&json!({"id": hex(&one())}).to_string()));
    assert_eq!(
        text.read(&world.item("", open).answer),
        json!({"data": {"letter": null}})
    );
    assert_eq!(world.log, Vec::<String>::new());
    // And a check is refused.
    assert!(check(&mut world, "").is_err());
}

#[test]
fn a_live_query_and_a_check_are_for_mails_own_view() {
    for c in casts() {
        let inbox = Prepared::new(INBOX);
        for (origin, from) in [
            ("tokens", "tokens/view"),
            ("mail", "tokens"),
            ("tokens", "mail/view"),
        ] {
            let mut world = bob_with_one(&c);
            let refused = world
                .call_from(
                    c.bob,
                    from,
                    origin,
                    "live",
                    psio::to_pssz(&(inbox.request("{}"),)),
                )
                .unwrap_err();
            assert!(refused.contains("own page"), "{origin} {from}: {refused}");
            let refused = world
                .call_from(c.bob, from, origin, "check", psio::to_pssz(&()))
                .unwrap_err();
            assert!(refused.contains("own page"), "{origin} {from}: {refused}");
            assert_eq!(world.log, Vec::<String>::new());
        }
    }
}

/// WHAT THE PAGE ASKS AND IS ANSWERED, kept for the page's own tests
/// (`ui/src/live.test.ts`): alice wrote "One" to bob, in two lines; carol's
/// file for bob holds a letter bob cannot open; bob wrote "Two" to alice;
/// and bob reads on a device whose clock says NOW.
#[test]
fn the_pages_queries_are_answered_and_the_bytes_are_kept_for_its_tests() {
    let c = &casts()[0];
    let mut world = World::with(&[c.alice, c.bob, c.carol]);
    let mut first = letter(c.alice, c.bob, one(), THEN_MS, "One");
    first.body = "The first line of One.\nIts second line.".into();
    put(&mut world, c.alice, c.bob, &[first]);
    // (Sealed to alice's key and found in carol's file for bob: bob's vault opens nothing of it.)
    put(
        &mut world,
        c.carol,
        c.alice,
        &[letter(
            c.carol,
            c.alice,
            id([0, 0, 0x40], 4),
            THEN_MS,
            "Not for bob",
        )],
    );
    let stray = world
        .files
        .remove(&(c.carol.to_string(), file_for(c.alice)))
        .unwrap();
    world
        .files
        .insert((c.carol.to_string(), file_for(c.bob)), stray);
    world
        .notices
        .insert((c.bob.to_string(), c.carol.to_string()));
    put(
        &mut world,
        c.bob,
        c.alice,
        &[letter(c.bob, c.alice, two(), THEN_MS + 60_000, "Two")],
    );
    world.fresh(c.bob);
    broker::set_now(NOW);
    let row_one = json!({
        "id": hex(&one()), "from": c.alice, "to": c.bob, "subject": "One",
        "firstLine": "The first line of One.", "timeMs": THEN_MS,
        "inReplyTo": "", "unread": true, "pending": false,
    });
    let (inbox, sent, text) = (
        Prepared::new(PAGE_INBOX),
        Prepared::new(PAGE_SENT),
        Prepared::new(PAGE_LETTER),
    );
    let of_one = json!({"id": hex(&one())}).to_string();
    kept("inbox.request", &inbox.request("{}"));
    kept("sent.request", &sent.request("{}"));
    kept("letter.request", &text.request(&of_one));

    let open = world.open(c.bob, inbox.request("{}"));
    let item = world.item(c.bob, open);
    assert_eq!(
        inbox.read(&item.answer),
        json!({"data": {"inbox": {
            "letters": [row_one], "unopened": 1, "readMs": NOW,
        }}})
    );
    kept("inbox.answer", &item.answer);

    let open = world.open(c.bob, sent.request("{}"));
    let item = world.item(c.bob, open);
    assert_eq!(
        sent.read(&item.answer),
        json!({"data": {"sent": {"letters": [{
            "id": hex(&two()), "from": c.bob, "to": c.alice, "subject": "Two",
            "firstLine": "The body of Two.", "timeMs": THEN_MS + 60_000,
            "inReplyTo": "", "unread": false, "pending": false,
        }], "readMs": NOW}}})
    );
    kept("sent.answer", &item.answer);

    let open = world.open(c.bob, text.request(&of_one));
    let item = world.item(c.bob, open);
    assert_eq!(
        text.read(&item.answer),
        json!({"data": {"letter": {"row": row_one, "body": "The first line of One.\nIts second line."}}})
    );
    kept("letter.answer", &item.answer);
    let open = world.open(
        c.bob,
        text.request(&json!({"id": hex(&id([0, 0, 0x30], 3))}).to_string()),
    );
    let item = world.item(c.bob, open);
    assert_eq!(text.read(&item.answer), json!({"data": {"letter": null}}));
    kept("letter.none.answer", &item.answer);

    // Nobody signed in, and a vault that is locked: the inbox is null with the reason.
    let mut world = World::with(&["alice", "bob"]);
    world.fresh("");
    let open = world.open("", inbox.request("{}"));
    let item = world.item("", open);
    assert_eq!(
        inbox.read(&item.answer)["errors"][0]["message"],
        "not-signed-in"
    );
    kept("inbox.nobody.answer", &item.answer);
    let mut world = bob_with_one(c);
    world.vault_locked = true;
    let open = world.open(c.bob, inbox.request("{}"));
    let item = world.item(c.bob, open);
    assert_eq!(
        inbox.read(&item.answer)["errors"][0]["message"],
        "vault-locked"
    );
    kept("inbox.locked.answer", &item.answer);
}
