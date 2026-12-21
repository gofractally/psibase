//! Chat's badge: what the plugin answers `badge` with, and each place it
//! raises `badge_changed`.
//!
//! The people who write to alice here do so with their own keys and a pen
//! of the test's ([`mail`]): each message says the time and has the id the
//! test gives it, so what a notice is made of is known to the last bit.

mod common;
use chat_core::schema::{self, ChatWire};
use chat_core::wire::{Attachment, Body, Message, Missed, Text};
use chat_core::{conv as ids, seal, Identity};
use common::*;
use psibase_client_plugin::badge::{Badge, Notice};

const ALICE: &str = "alice-4821";
const BOBBY: &str = "bobby-7302";
const CAROL: &str = "carol-5503";
const DANA: &str = "dana-6614";
const ERIN: &str = "erin-2290";

/// A time a little before the devices' clocks begin (`Host::start`): what
/// says it has come.
const THEN_MS: u64 = 1_699_999_000_000;

fn identity_of(user: &str) -> Identity {
    Identity::from_seed(
        &<[u8; 32]>::try_from(seed(user)).unwrap(),
        &[0xc0, 0xff, 0xee],
    )
}

/// The conversation of two accounts, as a view names it.
fn dm(a: &str, b: &str) -> String {
    psio::hex::to_hex_lower(&ids::dm(account(a), account(b)))
}

/// An id that begins with `first` (the twenty bits a notice's id takes of
/// it are its first five hex digits) and is no other message's.
fn id(first: [u8; 3], n: u8) -> [u8; 16] {
    let mut id = [n; 16];
    id[..3].copy_from_slice(&first);
    id
}

fn text(words: &str) -> Body {
    Body::Text(Text {
        text: words.to_string(),
        reply_to: None,
        attachments: vec![],
    })
}

fn file(words: &str, files: &[(&str, &str)]) -> Body {
    Body::Text(Text {
        text: words.to_string(),
        reply_to: None,
        attachments: files
            .iter()
            .map(|(name, mime)| Attachment {
                name: name.to_string(),
                mime: mime.to_string(),
                bytes: vec![7; 40],
            })
            .collect(),
    })
}

/// `from` writes to `to`, in the conversation of the two, by the chain's
/// mailbox: a message that says the time `sent_ms` and has the id `id`.
fn mail(world: &World, from: &str, to: &str, id: [u8; 16], sent_ms: u64, body: Body) {
    let (him, me) = (account(from), account(to));
    let message = Message {
        id,
        conv: ids::dm(me, him),
        sent_ms,
        body,
    };
    let sealed = seal::seal(
        &identity_of(from),
        him,
        1,
        &[identity_of(to).pinned(me, 1)],
        &message,
        &[id[15]; 64],
    )
    .unwrap();
    world.chain(|chain| {
        chain
            .send(
                him,
                vec![me],
                schema::pack(&ChatWire::Mail(sealed)).unwrap(),
            )
            .unwrap()
    });
}

/// The badge, as the app's own view is answered it.
fn badge(peer: &Peer) -> Badge {
    peer.call("badge", ())
}

/// Every value the plugin raised as `badge_changed` since this was last
/// asked, in order.
fn raised(peer: &Peer) -> Vec<Badge> {
    peer.take_events()
        .into_iter()
        .filter(|(event, _)| event == "badge_changed")
        .map(|(_, body)| {
            psio::from_pssz::<chat_client_plugin::api::events::api::args::badge_changed>(&body)
                .unwrap()
                .badge
        })
        .collect()
}

/// What came is delivered to `peer`; what its plugin raised for it.
fn heard(world: &World, peer: &Peer) -> Vec<Badge> {
    world.settle(&[peer]);
    raised(peer)
}

fn notice(id: u64, title: &str, text: &str, conv: &str, at: u32) -> Notice {
    Notice {
        id,
        title: title.to_string(),
        text: text.to_string(),
        path: format!("/c/{conv}"),
        at,
    }
}

fn of(count: u32, notices: &[&Notice]) -> Badge {
    Badge {
        count,
        notices: notices.iter().map(|notice| (*notice).clone()).collect(),
    }
}

/// Alice, with her seed open, and people who each have chat keys and whom
/// she has opened a conversation with (so that none is a stranger).
fn alice_who_knows(world: &World, people: &[&str]) -> (Peer, Vec<Peer>) {
    let alice = world.member(ALICE);
    let others: Vec<Peer> = people.iter().map(|name| world.member(name)).collect();
    for name in people {
        alice.open_dm(name);
    }
    world.settle(&[&alice]);
    raised(&alice);
    (alice, others)
}

#[test]
fn the_count_is_conversations_and_each_has_one_notice_about_its_newest_unread_message() {
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY, CAROL]);
    let (with_bobby, with_carol) = (dm(ALICE, BOBBY), dm(ALICE, CAROL));
    assert_eq!(badge(&alice), Badge::default());

    // SOMETHING CAME: one conversation holds something, and the notice is about that message.
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0xab, 0xcd, 0xef], 1),
        THEN_MS + 100_250,
        text("Lunch on Friday?"),
    );
    let first = notice(
        ((THEN_MS + 100_250) << 20) | 0xabcde,
        BOBBY,
        "Lunch on Friday?",
        &with_bobby,
        1_699_999_100,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&first])]);
    assert_eq!(badge(&alice), of(1, &[&first]));

    // A SECOND MESSAGE IN IT: still ONE conversation, and its notice is the newer message's now, with a
    // greater id. The text is the message's first line that says anything.
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0x00, 0x00, 0x1f], 2),
        THEN_MS + 160_000,
        text("\n  Or Thursday  \nI am free both days"),
    );
    let second = notice(
        ((THEN_MS + 160_000) << 20) | 0x00001,
        BOBBY,
        "Or Thursday",
        &with_bobby,
        1_699_999_160,
    );
    assert!(second.id > first.id);
    assert_eq!(heard(&world, &alice), [of(1, &[&second])]);

    // WHAT ALICE WRITES HERSELF is nothing that waits for her: it is the newest line there, and the notice
    // stays bobby's.
    alice.send(&with_bobby, "On my way");
    assert_eq!(raised(&alice), []);
    assert_eq!(badge(&alice), of(1, &[&second]));

    // ONE THAT COMES LATE AND SAYS AN EARLIER TIME is not the newest: the count and the notice stand, and
    // nobody is told anything.
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0xff, 0xff, 0xff], 3),
        THEN_MS + 130_000,
        text("(sent from the train)"),
    );
    assert_eq!(heard(&world, &alice), []);
    assert_eq!(alice.conv(&with_bobby).unwrap().unread, 3);
    assert_eq!(alice.lines(&with_bobby).last().unwrap().text, "On my way");
    assert_eq!(badge(&alice), of(1, &[&second]));

    // ANOTHER CONVERSATION: two now, the newest first.
    mail(
        &world,
        CAROL,
        ALICE,
        id([0x12, 0x34, 0x56], 4),
        THEN_MS + 200_999,
        text("The draft is in our folder"),
    );
    let hers = notice(
        ((THEN_MS + 200_999) << 20) | 0x12345,
        CAROL,
        "The draft is in our folder",
        &with_carol,
        1_699_999_200,
    );
    assert_eq!(heard(&world, &alice), [of(2, &[&hers, &second])]);

    // VIEWING ONE takes it out of the count, and its notice with it; viewing it again changes nothing.
    alice.mark_read(&with_bobby);
    assert_eq!(raised(&alice), [of(1, &[&hers])]);
    alice.mark_read(&with_bobby);
    assert_eq!(raised(&alice), []);
    alice.mark_read(&with_carol);
    assert_eq!(raised(&alice), [Badge::default()]);
    assert_eq!(badge(&alice), Badge::default());

    // WHAT WAS VIEWED IS NEVER A NOTICE AGAIN: one more comes that says an earlier time than the newest
    // alice has read. It is the unread one, and the notice is about it.
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0x0a, 0x0b, 0x0c], 5),
        THEN_MS + 150_000,
        text("Did you get my note?"),
    );
    let late = notice(
        ((THEN_MS + 150_000) << 20) | 0x0a0b0,
        BOBBY,
        "Did you get my note?",
        &with_bobby,
        1_699_999_150,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&late])]);
}

#[test]
fn a_notice_says_what_a_message_is_where_it_has_no_words() {
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY]);
    let with_bobby = dm(ALICE, BOBBY);
    // What bobby sends, and what the notice says of it.
    let sent = [
        (
            file("", &[("beach.jpg", "image/jpeg")]),
            "Picture".to_string(),
        ),
        (
            file("", &[("a.png", "image/png"), ("b.webp", "image/webp")]),
            "Picture".to_string(),
        ),
        (
            file("", &[("offer.pdf", "application/pdf")]),
            "Attachment".to_string(),
        ),
        (
            file(
                "",
                &[("a.png", "image/png"), ("offer.pdf", "application/pdf")],
            ),
            "Attachment".to_string(),
        ),
        (
            file("Look at this", &[("beach.jpg", "image/jpeg")]),
            "Look at this".to_string(),
        ),
        (
            Body::Missed(Missed {
                call: [5; 16],
                video: false,
            }),
            "Missed call".to_string(),
        ),
        // (A line longer than a notice's: the library cuts it to eighty characters.)
        (text(&"\u{e9}".repeat(200)), "\u{e9}".repeat(80)),
    ];
    let mut wrong: Vec<(usize, String)> = Vec::new();
    for (n, (body, says)) in sent.into_iter().enumerate() {
        mail(
            &world,
            BOBBY,
            ALICE,
            id([0, 0, 0], n as u8 + 1),
            THEN_MS + n as u64,
            body,
        );
        world.settle(&[&alice]);
        let got = badge(&alice);
        assert_eq!((got.count, got.notices.len()), (1, 1), "{got:?}");
        assert_eq!(got.notices[0].path, format!("/c/{with_bobby}"));
        if got.notices[0].text != says {
            wrong.push((n, got.notices[0].text.clone()));
        }
    }
    assert_eq!(wrong, [], "what a notice says of a message, wrongly");
}

#[test]
fn a_request_is_one_of_the_count_until_it_is_accepted_or_declined_and_its_notice_never_says_its_words(
) {
    let world = World::new();
    let alice = world.member(ALICE);
    let _strangers = (world.member(DANA), world.member(ERIN));
    raised(&alice);
    let (with_dana, with_erin) = (dm(ALICE, DANA), dm(ALICE, ERIN));

    // SOMEBODY ALICE DOES NOT KNOW WRITES, twice: one request, and nothing of what was written is in its notice.
    mail(
        &world,
        DANA,
        ALICE,
        id([0x10, 0x00, 0x00], 1),
        THEN_MS + 1_000,
        text("You do not know me"),
    );
    let asked = notice(
        ((THEN_MS + 1_000) << 20) | 0x10000,
        DANA,
        "Message request",
        &with_dana,
        1_699_999_001,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&asked])]);
    mail(
        &world,
        DANA,
        ALICE,
        id([0x20, 0x00, 0x00], 2),
        THEN_MS + 2_000,
        text("Here is an offer"),
    );
    let again = notice(
        ((THEN_MS + 2_000) << 20) | 0x20000,
        DANA,
        "Message request",
        &with_dana,
        1_699_999_002,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&again])]);
    assert!(alice.conv(&with_dana).unwrap().request);

    // A second request, of somebody else.
    mail(
        &world,
        ERIN,
        ALICE,
        id([0x30, 0x00, 0x00], 3),
        THEN_MS + 3_000,
        text("Is this alice?"),
    );
    let hers = notice(
        ((THEN_MS + 3_000) << 20) | 0x30000,
        ERIN,
        "Message request",
        &with_erin,
        1_699_999_003,
    );
    assert_eq!(heard(&world, &alice), [of(2, &[&hers, &again])]);

    // ACCEPTED: it is a conversation that holds two unread messages, and its notice says the newest one's words.
    alice.done("accept_request", (with_dana.clone(),));
    let words = Notice {
        text: "Here is an offer".to_string(),
        ..again.clone()
    };
    assert_eq!(raised(&alice), [of(2, &[&hers, &words])]);

    // DECLINED: it is gone, and it is no longer one of the count.
    alice.done("decline_request", (with_erin.clone(),));
    assert_eq!(raised(&alice), [of(1, &[&words])]);

    // A REQUEST THAT WAS MARKED READ still waits for its answer: one of the count, with nothing to say of it.
    let _carol = world.member(CAROL);
    mail(
        &world,
        CAROL,
        ALICE,
        id([0x50, 0x00, 0x00], 5),
        THEN_MS + 5_000,
        text("We met at the fair"),
    );
    world.settle(&[&alice]);
    raised(&alice);
    alice.mark_read(&dm(ALICE, CAROL));
    assert_eq!(raised(&alice), [of(2, &[&words])]);
}

#[test]
fn somebody_unknown_who_puts_alice_into_a_group_makes_a_request_with_a_notice_before_anybody_writes(
) {
    let world = World::new();
    let (alice, dana) = (world.member(ALICE), world.member(DANA));
    raised(&alice);
    let conv: String = dana.call(
        "create_group",
        (
            "Trip".to_string(),
            vec![ALICE.to_string()],
            None::<chat_client_plugin::api::OutPicture>,
        ),
    );
    dana.done(
        "rename_group",
        (conv.clone(), "Trip to the coast".to_string()),
    );
    // (Alice's clock is past the times dana's lines say: each stands at its own time on her device.)
    alice.level_with(&dana);
    alice.wait(1_000);
    let told = heard(&world, &alice);
    // What made the request: the last line of the group's log, which dana made.
    let line = alice
        .lines(&conv)
        .into_iter()
        .rfind(|line| line.kind == "group" && line.from == DANA)
        .expect("a line of the group's log");
    let asked = notice(
        (line.sent_ms << 20) | u64::from_str_radix(&line.id[..5], 16).unwrap(),
        "Trip to the coast",
        "Message request",
        &conv,
        (line.sent_ms / 1000) as u32,
    );
    assert_eq!(told.last(), Some(&of(1, &[&asked])), "{told:?}");
    assert_eq!(line.note, "renamed");
    assert!(alice.conv(&conv).unwrap().request);
    assert_eq!(alice.conv(&conv).unwrap().unread, 0);
}

#[test]
fn a_notices_id_and_time_are_the_messages_own_word_and_not_this_devices_clock() {
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY, CAROL]);
    let (with_bobby, with_carol) = (dm(ALICE, BOBBY), dm(ALICE, CAROL));
    // Bobby's clock runs a day ahead of alice's.
    let ahead = alice.clock() + 86_400_000;
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0x77, 0x77, 0x77], 1),
        ahead,
        text("See you yesterday"),
    );
    let his = notice(
        (ahead << 20) | 0x77777,
        BOBBY,
        "See you yesterday",
        &with_bobby,
        (ahead / 1000) as u32,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&his])]);
    // (In the conversation the line stands at the moment it came, by alice's clock: not what the notice says.)
    let stands = alice.lines(&with_bobby)[0].sent_ms;
    assert!(stands < ahead - 80_000_000, "{stands} {ahead}");
    // What he writes next says the time it is. It stands after the first in the conversation, and it is
    // not the newest by what the two say: the notice stays the first one's, and nobody is told anything.
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0x11, 0x11, 0x11], 2),
        alice.clock(),
        text("My clock was wrong"),
    );
    assert_eq!(heard(&world, &alice), []);
    assert_eq!(
        alice.texts(&with_bobby),
        ["See you yesterday", "My clock was wrong"]
    );
    assert_eq!(badge(&alice), of(1, &[&his]));

    // A TIME NO ID HOLDS (past the year 2527) is the last one an id holds, and the last second a time holds.
    mail(
        &world,
        CAROL,
        ALICE,
        id([0x01, 0x02, 0x03], 3),
        (1 << 44) + 5_000,
        text("From the end of time"),
    );
    let hers = notice(
        (((1u64 << 44) - 1) << 20) | 0x01020,
        CAROL,
        "From the end of time",
        &with_carol,
        u32::MAX,
    );
    assert_eq!(heard(&world, &alice), [of(2, &[&hers, &his])]);

    // THE SAME AFTER THE DEVICE IS STARTED AGAIN, from what it kept.
    let alice = world.restart(alice);
    assert_eq!(badge(&alice), of(2, &[&hers, &his]));
}

#[test]
fn two_lines_that_would_make_one_id_are_one_notice_and_the_badge_stands() {
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY, CAROL, DANA]);
    // Two people write in the same millisecond, with ids that begin with the same twenty bits.
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0xab, 0xcd, 0xe1], 1),
        THEN_MS + 500,
        text("From bobby"),
    );
    mail(
        &world,
        CAROL,
        ALICE,
        id([0xab, 0xcd, 0xe2], 2),
        THEN_MS + 500,
        text("From carol"),
    );
    mail(
        &world,
        DANA,
        ALICE,
        id([0x00, 0x00, 0x00], 3),
        THEN_MS + 100,
        text("From dana"),
    );
    world.settle(&[&alice]);
    // Of the two, the one whose conversation's id is the lesser: the same on every device.
    let (first, who) = if dm(ALICE, BOBBY) < dm(ALICE, CAROL) {
        (dm(ALICE, BOBBY), BOBBY)
    } else {
        (dm(ALICE, CAROL), CAROL)
    };
    let kept = notice(
        ((THEN_MS + 500) << 20) | 0xabcde,
        who,
        if who == BOBBY {
            "From bobby"
        } else {
            "From carol"
        },
        &first,
        1_699_999_000,
    );
    let older = notice(
        (THEN_MS + 100) << 20,
        DANA,
        "From dana",
        &dm(ALICE, DANA),
        1_699_999_000,
    );
    // All three are of the count.
    assert_eq!(badge(&alice), of(3, &[&kept, &older]));
}

#[test]
fn the_count_says_every_conversation_and_the_notices_are_the_eight_that_say_the_latest_times() {
    let world = World::new();
    let names: Vec<String> = (1..=9).map(|n| format!("writer-{n}{n}{n}{n}")).collect();
    let people: Vec<&str> = names.iter().map(String::as_str).collect();
    let (alice, _others) = alice_who_knows(&world, &people);
    // Each writes once; the times they say are not in the order they write in.
    let order = [4u64, 9, 1, 7, 3, 8, 2, 6, 5];
    for (n, name) in people.iter().enumerate() {
        mail(
            &world,
            name,
            ALICE,
            id([0, 0, 0], n as u8 + 1),
            THEN_MS + order[n] * 1_000,
            text("Hello"),
        );
    }
    world.settle(&[&alice]);
    let got = badge(&alice);
    assert_eq!(got.count, 9);
    assert_eq!(
        got.notices
            .iter()
            .map(|notice| u64::from(notice.at) - THEN_MS / 1000)
            .collect::<Vec<_>>(),
        [9, 8, 7, 6, 5, 4, 3, 2]
    );
    assert_eq!(got.notices[0].title, people[1]);
}

#[test]
fn while_the_seed_is_not_open_the_badge_is_nothing_and_opening_it_says_what_waits() {
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY]);
    let with_bobby = dm(ALICE, BOBBY);
    // Her device is off when bobby writes, and is started with the seed not opened yet.
    let kept = alice.stop();
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0xab, 0xcd, 0xef], 1),
        THEN_MS + 100_250,
        text("Lunch on Friday?"),
    );
    let alice = Peer::start(&world.chain, ALICE, kept);
    // SIGNED IN: the account's first value is said, and it is what the plugin knows: nothing.
    assert_eq!(raised(&alice), [Badge::default()]);
    assert_eq!(badge(&alice), Badge::default());
    assert_eq!(heard(&world, &alice), []);

    // THE SEED IS OPENED: the inbox is read, and what waits is said.
    alice.unlock();
    let first = notice(
        ((THEN_MS + 100_250) << 20) | 0xabcde,
        BOBBY,
        "Lunch on Friday?",
        &with_bobby,
        1_699_999_100,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&first])]);

    // Started again: the device kept an unread message, and says nothing of it before the seed is open.
    let alice = Peer::start(&world.chain, ALICE, alice.stop());
    assert_eq!(raised(&alice), [Badge::default()]);
    assert_eq!(badge(&alice), Badge::default());
    alice.unlock();
    assert_eq!(raised(&alice), [of(1, &[&first])]);
}

#[test]
fn another_account_signed_in_is_told_nothing_of_the_account_whose_seed_was_open() {
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY]);
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0xab, 0xcd, 0xef], 1),
        THEN_MS + 100_250,
        text("Lunch on Friday?"),
    );
    let first = notice(
        ((THEN_MS + 100_250) << 20) | 0xabcde,
        BOBBY,
        "Lunch on Friday?",
        &dm(ALICE, BOBBY),
        1_699_999_100,
    );
    assert_eq!(heard(&world, &alice), [of(1, &[&first])]);

    // CAROL IS SIGNED IN to the same instance: alice's seed, which was open, is dropped there and then
    // (the guard of a sign-in), and carol is told what the plugin knows of carol: nothing.
    alice.on(|host| host.sign_in(CAROL));
    assert_eq!(raised(&alice), [Badge::default()]);
    assert_eq!(badge(&alice), Badge::default());
    // ALICE AGAIN: HER SEED IS NOT OPEN ANY MORE, so nothing is said of what waits for her, as at a
    // first use of the device.
    alice.on(|host| host.sign_in(ALICE));
    assert_eq!(raised(&alice), [Badge::default()]);
    assert_eq!(badge(&alice), Badge::default());
    // She opens it: the device kept what she had not read, and her badge is what it was.
    alice.unlock();
    assert_eq!(raised(&alice), [of(1, &[&first])]);
    assert_eq!(badge(&alice), of(1, &[&first]));
}

#[test]
fn the_badge_is_answered_to_chats_own_view_and_declared_as_a_page_is_handed_it() {
    use psio::pssz::schema_ir::Schema;
    use psio::pssz_dynamic::json::pssz_to_json;
    let world = World::new();
    let (alice, _others) = alice_who_knows(&world, &[BOBBY]);
    mail(
        &world,
        BOBBY,
        ALICE,
        id([0xab, 0xcd, 0xef], 1),
        THEN_MS + 100_250,
        text("Lunch on Friday?"),
    );
    world.settle(&[&alice]);
    let event = alice
        .take_events()
        .into_iter()
        .rfind(|(event, _)| event == "badge_changed")
        .expect("badge_changed")
        .1;

    // NOT THE LANDING PAGE (which is answered the card), not another app's plugin or view.
    for (origin, from) in [("www", "www"), ("shop", "shop"), ("shop", "shop/view")] {
        let refused =
            alice.on(move |host| host.raw_from(origin, from, "badge", psio::to_pssz(&())));
        assert_eq!(
            refused,
            Err("badge: an app's badge is answered to its own view".to_string())
        );
    }

    // AS A PAGE IS HANDED IT: the answer and the event, read by the plugin's own schema. (The id is above
    // 2^53 - 1, which a page is handed as digits in text.)
    let schema: Schema = psio::from_pssz(&chat_client_plugin::__schema()).unwrap();
    let method = schema
        .interfaces
        .iter()
        .filter(|interface| !interface.name.ends_with(".events"))
        .find_map(|interface| interface.funcs.iter().find(|func| func.name == "badge"))
        .expect("the plugin declares `badge`");
    let answer = alice.on(|host| host.raw("badge", psio::to_pssz(&())).unwrap());
    let value = format!(
        r#"{{"count":1,"notices":[{{"id":"1782578256544447710","title":"bobby-7302","text":"Lunch on Friday?","path":"/c/{}","at":1699999100}}]}}"#,
        dm(ALICE, BOBBY)
    );
    let (text, _) =
        pssz_to_json::<psio::IJson>(&schema, method.result.as_ref().unwrap(), &answer).unwrap();
    assert_eq!(text, value);
    let arguments = schema
        .get("chat.events.badge_changed")
        .expect("the plugin declares `badge_changed` among its events");
    let (text, _) = pssz_to_json::<psio::IJson>(&schema, arguments, &event).unwrap();
    assert_eq!(text, format!(r#"{{"badge":{value}}}"#));
}

// ------------------------------------------------ accounts, by their names

/// An account whose number does not read back (the text of its number is `#...`), and a second one.
const LONG: &str = "barnaby-longname-7302";
const LONGER: &str = "clement-longname-5503";
/// Alice's place taken by an account of that kind.
const LONG_ALICE: &str = "alexandra-longname-4821";

/// Every `account_names` this device's plugin asked its host: the numbers of each.
fn names_asked(peer: &Peer) -> Vec<Vec<u64>> {
    peer.on(|host| host.name_calls.clone())
}

#[test]
fn a_notice_of_a_conversation_of_two_is_titled_with_the_other_accounts_name() {
    for me in [ALICE, LONG_ALICE] {
        assert!(name(account(LONG)).starts_with('#') && name(account(LONGER)).starts_with('#'));
        let world = World::new();
        let alice = world.member(me);
        let _others: Vec<Peer> = [BOBBY, LONG, LONGER]
            .iter()
            .map(|name| world.member(name))
            .collect();
        for name in [BOBBY, LONG, LONGER] {
            alice.open_dm(name);
        }
        world.settle(&[&alice]);
        raised(&alice);
        // (Nothing waits: no account is asked for.)
        assert_eq!(
            (badge(&alice), names_asked(&alice)),
            (Badge::default(), Vec::new())
        );

        // TWO WRITE whose numbers do not read back, and one whose number is its name: each notice is
        // titled with the NAME. The host was asked once, for the two together: the badge is looked at as
        // each mail comes, and a name that is had is not asked for again.
        for (n, name) in [LONG, LONGER, BOBBY].iter().enumerate() {
            mail(
                &world,
                name,
                me,
                id([0, 0, n as u8 + 1], n as u8 + 1),
                THEN_MS + (n as u64 + 1) * 1_000,
                text("Hello"),
            );
        }
        let told = heard(&world, &alice);
        let titles = |badge: &Badge| -> Vec<String> {
            badge
                .notices
                .iter()
                .map(|notice| notice.title.clone())
                .collect()
        };
        let mut two = vec![account(LONG), account(LONGER)];
        two.sort();
        assert_eq!(
            (
                titles(told.last().expect("a badge")),
                titles(&badge(&alice)),
                names_asked(&alice)
            ),
            (
                vec![BOBBY.to_string(), LONGER.to_string(), LONG.to_string()],
                vec![BOBBY.to_string(), LONGER.to_string(), LONG.to_string()],
                vec![two]
            )
        );
    }
}

/// THE FAULT (gofractally/psibase#2880, 2): what the host says for a number believed whatever it is, so
/// that a notice is titled with ANOTHER account's name.
#[test]
fn a_notice_is_titled_with_a_name_only_if_the_name_gives_back_the_accounts_number() {
    for me in [ALICE, LONG_ALICE] {
        let world = World::new();
        let alice = world.member(me);
        let _others: Vec<Peer> = [LONG, LONGER]
            .iter()
            .map(|name| world.member(name))
            .collect();
        for name in [LONG, LONGER] {
            alice.open_dm(name);
        }
        world.settle(&[&alice]);
        raised(&alice);
        // THIS HOST DOES NOT KEEP THE RULE: for the first account it answers the name of ANOTHER account,
        // one that is registered and whose number does not read back either; for the second, text that
        // is no name.
        let (long, longer) = (account(LONG), account(LONGER));
        alice.on(move |host| {
            host.names.host_says(long, Some(LONGER));
            host.names.host_says(longer, Some("Not A Name"));
        });
        for (n, name) in [LONG, LONGER].iter().enumerate() {
            mail(
                &world,
                name,
                me,
                id([0, 0, n as u8 + 1], n as u8 + 1),
                THEN_MS + (n as u64 + 1) * 1_000,
                text("Hello"),
            );
        }
        let titles = |badge: &Badge| -> Vec<String> {
            badge
                .notices
                .iter()
                .map(|notice| notice.title.clone())
                .collect()
        };
        let told = heard(&world, &alice);
        let mut two = vec![long, longer];
        two.sort();
        // Neither is taken: each notice is titled with the text of its account's number, in what was
        // raised and in what the call answers. And neither was kept: the call asked for both again.
        let asked = names_asked(&alice).len();
        assert_eq!(
            (
                titles(told.last().expect("a badge")),
                titles(&badge(&alice)),
                names_asked(&alice)[asked..].to_vec()
            ),
            (
                vec![name(longer), name(long)],
                vec![name(longer), name(long)],
                vec![two.clone()]
            )
        );

        // A host that gives each account's own name is taken at its word, and that name is kept: the
        // badge after it asks nothing.
        alice.on(move |host| {
            host.names.host_says(long, None);
            host.names.host_says(longer, None);
        });
        mail(
            &world,
            LONG,
            me,
            id([0, 0, 3], 3),
            THEN_MS + 3_000,
            text("Again"),
        );
        let told = heard(&world, &alice);
        let asked = names_asked(&alice);
        assert_eq!(
            (
                titles(told.last().expect("a badge")),
                asked.last(),
                titles(&badge(&alice)),
                names_asked(&alice).len()
            ),
            (
                vec![LONG.to_string(), LONGER.to_string()],
                Some(&two),
                vec![LONG.to_string(), LONGER.to_string()],
                asked.len()
            )
        );
    }
}

#[test]
fn a_host_that_names_no_account_fails_the_badge_that_had_one_to_name_and_no_other() {
    for me in [ALICE, LONG_ALICE] {
        let world = World::new();
        let alice = world.member(me);
        let _others: Vec<Peer> = [BOBBY, LONG]
            .iter()
            .map(|name| world.member(name))
            .collect();
        for name in [BOBBY, LONG] {
            alice.open_dm(name);
        }
        world.settle(&[&alice]);
        raised(&alice);
        alice.on(|host| host.names_fail = Some("this host names no account".to_string()));

        // An account whose number is its name writes: the badge is said, and the host is not asked.
        mail(
            &world,
            BOBBY,
            me,
            id([0, 0, 1], 1),
            THEN_MS + 1_000,
            text("Hello"),
        );
        let told = heard(&world, &alice);
        assert_eq!(
            (
                told.last().map(|badge| badge.notices[0].title.clone()),
                names_asked(&alice)
            ),
            (Some(BOBBY.to_string()), Vec::new())
        );
        // One whose number does not read back writes: nothing is raised, and the badge fails with the
        // host's words. No notice says the text of a number in a name's place.
        mail(
            &world,
            LONG,
            me,
            id([0, 0, 2], 2),
            THEN_MS + 2_000,
            text("Hello"),
        );
        let told = heard(&world, &alice);
        let failed = alice
            .try_call::<_, Badge>("badge", ())
            .err()
            .unwrap_or_default();
        assert_eq!(
            (told, failed.contains("this host names no account")),
            (Vec::new(), true),
            "{failed}"
        );
    }
}
