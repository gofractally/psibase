//! The chain's inbox as the plugin reads it: a mail stays there until its acknowledgement lands, and
//! the inbox is read from its first page whenever events may have been missed. What is asked of the
//! plugin here: A MAIL IT HANDLED IS KNOWN BEFORE IT IS OPENED (by its id and its bytes) and nothing
//! is read for it again; an id is let go of when its mail left the inbox; and a refused
//! acknowledgement looks for its mails only as far as the last of them.
//!
//! What can be seen from outside of a mail being opened: its sender's key is asked for where it is not
//! pinned, and a mail that opens is looked for in the replay set (one row of the table `Env`).
//!
//! EVERY TEST IS PLAYED TWICE ([`both`]): signed in with a name whose number gives the name back, and
//! with one that is hashed.

mod common;

use chat_core::schema::{self, ChatWire};
use chat_core::wire::{Body, Message, Text};
use chat_core::{conv, seal, Identity};
use common::{account, name, seed, Mail, Peer, World, CHAIN_ID};

const READABLE: &str = "alice-4821";
const HASHED: &str = "alexandra-longname-4821";
const BOBBY: &str = "bobby-7302";
const CAROL: &str = "carol-5503";

/// Where every played device's clock starts.
const T0: u64 = 1_700_000_000_000;

fn both(test: fn(&str)) {
    assert_eq!(name(account(READABLE)), READABLE);
    assert!(name(account(HASHED)).starts_with('#'));
    test(READABLE);
    test(HASHED);
}

fn identity_of(user: &str) -> Identity {
    Identity::from_seed(
        &seed(user).try_into().unwrap(),
        &psio::hex::from_hex(CHAIN_ID).unwrap(),
    )
}

/// The conversation of two accounts, as a view names it.
fn dm(a: &str, b: &str) -> String {
    psio::hex::to_hex_lower(&conv::dm(account(a), account(b)))
}

/// A text of `from` for `to`, sealed and in its envelope, made outside any device.
fn sealed(from: &str, to: &str, words: &str, id: u8) -> Vec<u8> {
    let message = Message {
        id: [id; 16],
        conv: conv::dm(account(from), account(to)),
        sent_ms: T0 + u64::from(id),
        body: Body::Text(Text {
            text: words.to_string(),
            ..Text::default()
        }),
    };
    let sealed = seal::seal(
        &identity_of(from),
        account(from),
        1,
        &[identity_of(to).pinned(account(to), 1)],
        &message,
        &[id; 64],
    )
    .unwrap();
    schema::pack(&ChatWire::Mail(sealed)).unwrap()
}

/// The service's `send`: the mail is in the inbox and its event is said. Its id.
fn post(world: &World, from: &str, to: &str, body: Vec<u8>) -> u64 {
    world.chain(|chain| chain.send(account(from), vec![account(to)], body).unwrap())
}

/// A row of the inbox that no event says: one that came while nothing was heard, or that a fork
/// brought (the same id with other bytes, or a row whose acknowledgement was undone).
fn put(world: &World, id: u64, from: &str, to: &str, body: Vec<u8>) {
    world.chain(|chain| {
        chain.last = chain.last.max(id);
        chain.mails.insert(
            id,
            Mail {
                id,
                from: account(from),
                to: vec![account(to)],
                body,
            },
        );
    });
}

/// The ids of the user's inbox on the chain.
fn inbox(world: &World, user: &str) -> Vec<u64> {
    world.chain(|chain| chain.inbox(user))
}

/// How many queries the plugin has asked the node.
fn queries(peer: &Peer) -> usize {
    peer.on(|host| host.node_queries.len())
}

/// What the plugin asked the node from its `from`-th query on, in order: the inbox with its mails'
/// bodies (`inbox`), the inbox without them (`inbox ids`), an account's key row (`keysOf`).
fn asked(peer: &Peer, from: usize) -> Vec<&'static str> {
    peer.on(move |host| {
        host.node_queries[from..]
            .iter()
            .map(|query| {
                if query.contains("inbox(") && query.contains(" body") {
                    "inbox"
                } else if query.contains("inbox(") {
                    "inbox ids"
                } else if query.contains("keysOf(") {
                    "keysOf"
                } else {
                    "another"
                }
            })
            .collect()
    })
}

/// How many rows the plugin has asked this device's store for.
fn reads(peer: &Peer) -> usize {
    peer.on(|host| host.reads.len())
}

/// How many rows of the replay set the plugin asked the store for from its `from`-th read on.
fn replay_reads(peer: &Peer, from: usize) -> usize {
    peer.on(move |host| {
        host.reads[from..]
            .iter()
            .filter(|(table, _)| table == "Env")
            .count()
    })
}

/// The node ends the subscription and answers the next one: events may have passed, and the plugin
/// reads the inbox from its first page.
fn missed(peer: &Peer) {
    peer.on(|host| {
        host.drop_subscription();
        host.resume_subscription();
    });
}

/// Whether the plugin has this conversation (a request too).
fn has(peer: &Peer, conv: &str) -> bool {
    peer.try_done("opened", (conv.to_string(),)).is_ok()
}

/// The user and Bobby, both with their keys on the chain; the user's device has heard it all.
fn two(user: &str) -> (World, Peer) {
    let world = World::new();
    let me = world.member(user);
    drop(world.member(BOBBY));
    world.settle(&[&me]);
    (world, me)
}

// ------------------------------------------------- a mail that was handled

#[test]
fn a_mail_handled_here_is_not_opened_again_while_it_is_still_in_the_inbox() {
    both(|user| {
        let (world, me) = two(user);
        let conv = dm(user, BOBBY);
        let id = post(&world, BOBBY, user, sealed(BOBBY, user, "hello", 1));

        // THE MAIL COMES (its event), and the page does not sync: it is in its conversation, its
        // acknowledgement is owed, and its row is still in the inbox. (Opened, it was looked for in
        // the replay set: one row.)
        let before = reads(&me);
        me.on(|host| host.pump());
        assert_eq!(me.texts(&conv), ["hello"]);
        assert_eq!((me.status().pending, inbox(&world, user)), (1, vec![id]));
        assert_eq!(replay_reads(&me, before), 1);

        // EVENTS MAY HAVE PASSED: the inbox is read again from its first page, and the mail is in
        // it. It is known, and no row is read for it.
        let (before, from) = (reads(&me), queries(&me));
        missed(&me);
        assert_eq!(asked(&me, from), ["keysOf", "inbox"]);
        assert_eq!(
            replay_reads(&me, before),
            0,
            "a mail that was handled here was opened again"
        );

        // AND ONCE MORE: the read before this one showed the mail, and let go of nothing.
        let before = reads(&me);
        missed(&me);
        assert_eq!(
            replay_reads(&me, before),
            0,
            "a read that showed the mail let go of it"
        );
    });
}

#[test]
fn a_mail_on_a_later_page_of_the_inbox_is_known_as_well() {
    both(|user| {
        let (world, me) = two(user);
        // FIFTY MAILS that are no envelope of Chat's are the inbox's first page, and a message of
        // Bobby's is the first of its second. All are handled, and the page does not sync.
        noise(&world, user, 50);
        post(&world, BOBBY, user, sealed(BOBBY, user, "hello", 1));
        let before = reads(&me);
        me.on(|host| host.pump());
        assert_eq!((me.status().pending, replay_reads(&me, before)), (51, 1));

        // The inbox is read again, both pages. Nothing is let go of before its end: the message on
        // the second page is known when the read comes to it.
        let (before, from) = (reads(&me), queries(&me));
        missed(&me);
        assert_eq!(asked(&me, from), ["keysOf", "inbox", "inbox"]);
        assert_eq!(replay_reads(&me, before), 0);
    });
}

#[test]
fn a_mail_that_was_dropped_here_is_not_tried_again() {
    both(|user| {
        let world = World::new();
        let me = world.member(user);
        world.settle(&[&me]);
        // CAROL HAS NO CHAT KEY, and a mail under her name is in the inbox.
        world.account(CAROL);
        let conv = dm(user, CAROL);
        put(&world, 1, CAROL, user, sealed(CAROL, user, "hello", 1));
        let from = queries(&me);
        missed(&me);
        // Her key was asked for; there is none: the mail is dropped, and its acknowledgement is owed.
        assert_eq!(asked(&me, from), ["inbox", "keysOf"]);
        assert_eq!((has(&me, &conv), me.status().pending), (false, 1));

        // SHE OPENS CHAT, and the inbox is read again before the acknowledgement went: what was
        // dropped stays dropped (nothing is asked for it, and nothing is made of it).
        let _carol = world.member(CAROL);
        let from = queries(&me);
        missed(&me);
        assert_eq!((asked(&me, from), has(&me, &conv)), (vec!["inbox"], false));
    });
}

#[test]
fn an_id_that_is_another_mails_is_opened() {
    both(|user| {
        let (world, me) = two(user);
        let conv = dm(user, BOBBY);
        let id = post(&world, BOBBY, user, sealed(BOBBY, user, "hello", 1));
        me.on(|host| host.pump());
        assert_eq!(me.texts(&conv), ["hello"]);

        // A FORK: the id (a number of the service's counter) is another mail's now. It is not the
        // mail that was handled: it is opened.
        put(
            &world,
            id,
            BOBBY,
            user,
            sealed(BOBBY, user, "other words", 2),
        );
        missed(&me);
        assert_eq!(me.texts(&conv), ["hello", "other words"]);
    });
}

#[test]
fn a_mail_that_could_not_be_placed_is_not_taken_for_handled() {
    both(|user| {
        let (world, me) = two(user);
        let conv = dm(user, BOBBY);
        post(&world, BOBBY, user, sealed(BOBBY, user, "hello", 1));

        // THE NODE DOES NOT ANSWER when Bobby's key is asked for: the mail is not placed, and
        // nothing is owed for it.
        me.on(|host| {
            host.hold_queries = true;
            host.pump();
            host.fail_queries();
        });
        assert_eq!((has(&me, &conv), me.status().pending), (false, 0));

        // The inbox is read again: the mail is placed now.
        missed(&me);
        assert!(
            has(&me, &conv),
            "a mail that was never placed was taken for handled"
        );
    });
}

// ----------------------------------------------- an id that is let go of

#[test]
fn the_id_of_an_acknowledged_mail_is_let_go_of() {
    both(|user| {
        let (world, me) = two(user);
        let conv = dm(user, BOBBY);
        let body = sealed(BOBBY, user, "hello", 1);
        let id = post(&world, BOBBY, user, body.clone());

        // The mail comes, the page syncs, and the chain says the acknowledgement: the row is gone.
        world.settle(&[&me]);
        assert_eq!(me.texts(&conv), ["hello"]);
        assert_eq!((me.status().pending, inbox(&world, user)), (0, vec![]));

        // THE ROW IS THERE AGAIN (a fork undid the acknowledgement), and the inbox is read. The id
        // is not kept: the mail is opened, and looked for in the replay set.
        put(&world, id, BOBBY, user, body);
        let before = reads(&me);
        missed(&me);
        assert_eq!(replay_reads(&me, before), 1);
    });
}

#[test]
fn while_no_events_come_a_read_of_the_whole_inbox_lets_go_of_what_it_no_longer_shows() {
    both(|user| {
        let (world, me) = two(user);
        let conv = dm(user, BOBBY);
        // THE NODE SENDS THIS PLUGIN NO EVENTS (it has no room).
        me.on(|host| host.drop_subscription());
        let body = sealed(BOBBY, user, "hello", 1);
        let id = post(&world, BOBBY, user, body.clone());

        // The person comes back to the list: the mail is read and placed. The page syncs: it is
        // acknowledged, and no `Acked` is heard.
        me.done("refresh", ());
        assert_eq!(me.texts(&conv), ["hello"]);
        me.on(|host| host.page());
        assert_eq!((me.status().pending, inbox(&world, user)), (0, vec![]));

        // They come back: the whole inbox is read, and the mail is not in it.
        me.done("refresh", ());

        // THE ROW IS THERE AGAIN, and the next read meets it: its id is not kept. It is opened,
        // and looked for in the replay set.
        put(&world, id, BOBBY, user, body);
        let before = reads(&me);
        me.done("refresh", ());
        assert_eq!(replay_reads(&me, before), 1);
    });
}

// ------------------------------------- an acknowledgement the chain refused

/// `count` mails of Bobby's for the user that are no envelope of Chat's: each is dropped and its
/// acknowledgement owed, and no receipt is, so the transaction is the acknowledgement alone.
fn noise(world: &World, user: &str, count: u8) {
    for n in 0..count {
        post(world, BOBBY, user, vec![0xee, n]);
    }
}

#[test]
fn a_refused_acknowledgement_looks_for_its_mails_no_further_than_the_last_of_them() {
    both(|user| {
        let (world, me) = two(user);
        // FIFTY MAILS are handled and owed: the inbox's first page. One more is in the inbox that
        // this device has not heard of: the inbox has a second page.
        noise(&world, user, 50);
        me.on(|host| host.pump());
        assert_eq!(me.status().pending, 50);
        post(&world, BOBBY, user, vec![0xee, 50]);

        // THE CHAIN REFUSES THE ACKNOWLEDGEMENT. Its mails are looked for: the last of them is the
        // last of the first page, and the second is not asked for. They are there: still owed.
        world.chain(|chain| chain.refuse_next = Some("no such mail".to_string()));
        let from = queries(&me);
        me.on(|host| host.page());
        assert_eq!(asked(&me, from), ["inbox ids"]);
        assert_eq!(me.status().pending, 50);
    });
}

#[test]
fn a_refused_acknowledgement_looks_for_its_mails_as_far_as_the_last_of_them() {
    both(|user| {
        let (world, me) = two(user);
        // A HUNDRED AND ONE MAILS are handled and owed: three pages of the inbox. An
        // acknowledgement names 64: the first page's fifty, and fourteen of the second.
        noise(&world, user, 101);
        me.on(|host| host.pump());
        assert_eq!(me.status().pending, 101);

        // THE CHAIN REFUSES IT. Its mails are looked for on the first two pages, and the third is
        // not asked for. All 64 are there: every one of the 101 is still owed.
        world.chain(|chain| chain.refuse_next = Some("no such mail".to_string()));
        let from = queries(&me);
        me.on(|host| host.page());
        assert_eq!(asked(&me, from), ["inbox ids", "inbox ids"]);
        assert_eq!(me.status().pending, 101);
    });
}
