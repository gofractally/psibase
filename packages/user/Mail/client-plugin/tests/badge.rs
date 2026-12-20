//! Mail's badge: what the plugin answers `badge` with, and each place it
//! raises `badge_changed`.
//!
//! The letters here are written by the test's own pen ([`put`]): each says
//! the time and has the id the test gives it, so what a notice is made of
//! is known to the last bit.

mod common;

use common::{Person, World, APP, CHAIN};
use mail_client_plugin::api::{Inbox, Letter, Outbox, ID_LEN, OWN_KEY};
use mail_client_plugin::{badge as mail_badge, letters};
use psibase_client_plugin::badge::{Badge, Notice};

const ALICE: &str = "alice";
const BOB: &str = "bob";
const CAROL: &str = "carol";

/// 14 November 2023, 22:13:20 UTC, in milliseconds.
const THEN_MS: u64 = 1_700_000_000_000;
/// The same in seconds.
const THEN: u32 = 1_700_000_000;

/// An id whose first three bytes are `first` and that is no other letter's (`n`).
fn id(first: [u8; 3], n: u8) -> Vec<u8> {
    let mut id = vec![n; ID_LEN];
    id[..3].copy_from_slice(&first);
    id
}

fn letter(from: &str, to: &str, id: Vec<u8>, time_ms: u64, subject: &str) -> Letter {
    Letter {
        id,
        from: from.into(),
        to: to.into(),
        subject: subject.into(),
        body: format!("The body of {subject}."),
        time_ms,
        in_reply_to: None,
    }
}

/// `from`'s file for `to` holds exactly these letters, sealed as Mail seals
/// them, and the chain has the pair's notice.
fn put(world: &mut World, from: &str, to: &str, letters_: &[Letter]) {
    let (writer, reader) = (Person::new(from), Person::new(to));
    let mut outbox = Outbox::default();
    for (n, letter) in letters_.iter().enumerate() {
        let n = n as u8;
        outbox.letters.push(
            letters::seal(
                letter,
                &CHAIN,
                APP,
                &reader.receiver_key(),
                &writer.own_key(OWN_KEY),
                &[n.wrapping_mul(2).wrapping_add(21); 32],
                &[n.wrapping_mul(2).wrapping_add(22); 32],
            )
            .unwrap(),
        );
    }
    world.files.insert(
        (from.to_string(), format!("to/{to}")),
        psio::to_pssz(&outbox),
    );
    world.notices.insert((to.to_string(), from.to_string()));
}

/// The badge as the app's own view is answered it, by a module started new.
fn badge(world: &mut World, user: &str) -> Badge {
    psio::from_pssz(&world.call(user, "badge", psio::to_pssz(&())).unwrap()).unwrap()
}

/// The same, of the module as it stands.
fn badge_again(world: &mut World, user: &str) -> Badge {
    psio::from_pssz(&world.again(user, "badge", psio::to_pssz(&())).unwrap()).unwrap()
}

fn inbox_again(world: &mut World, user: &str) -> Inbox {
    psio::from_pssz(&world.again(user, "inbox", psio::to_pssz(&())).unwrap()).unwrap()
}

fn hex(id: &[u8]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn notice(id: u64, title: &str, text: &str, letter: &[u8], at: u32) -> Notice {
    Notice {
        id,
        title: title.into(),
        text: text.into(),
        path: format!("/l/{}", hex(letter)),
        at,
    }
}

/// How often the service was asked who left a notice: once for a read of the inbox.
fn reads(world: &World) -> usize {
    world.count("query query { notices(")
}

#[test]
fn a_notices_id_is_the_letters_time_and_the_start_of_its_id() {
    // 1,700,000,000,000 * 2^20 + 0xabcde.
    assert_eq!(
        mail_badge::notice_id(THEN_MS, &id([0xab, 0xcd, 0xef], 1)),
        1_782_579_200_000_703_710
    );
    // The twenty bits are the id's first five hex digits, and no more of it.
    assert_eq!(
        mail_badge::notice_id(1, &id([0x00, 0x00, 0x1f], 0xff)),
        (1 << 20) + 1
    );
    assert_eq!(
        mail_badge::notice_id(0, &id([0xff, 0xff, 0xff], 0)),
        0xf_ffff
    );
    // A later time is a greater id, whatever the letters' ids.
    assert!(
        mail_badge::notice_id(THEN_MS + 1, &id([0, 0, 0], 0))
            > mail_badge::notice_id(THEN_MS, &id([0xff, 0xff, 0xff], 0))
    );
    // A time past what 44 bits hold is the last one they hold: 2^64 - 2^20 + 0x12345.
    assert_eq!(
        mail_badge::notice_id(u64::MAX, &id([0x12, 0x34, 0x56], 0)),
        18_446_744_073_708_503_040 + 0x12345
    );
    assert_eq!(
        mail_badge::notice_id(1 << 44, &id([0x12, 0x34, 0x56], 0)),
        18_446_744_073_708_503_040 + 0x12345
    );
}

#[test]
fn the_badge_counts_the_unread_letters_and_tells_the_newest() {
    let mut world = World::with(&[ALICE, BOB, CAROL]);
    let (a1, a2, c1) = (
        id([0x10, 0x20, 0x30], 1),
        id([0xab, 0xcd, 0xef], 2),
        id([0x00, 0x00, 0x10], 3),
    );
    put(
        &mut world,
        ALICE,
        BOB,
        &[
            letter(ALICE, BOB, a1.clone(), THEN_MS, "Lunch on Friday"),
            letter(ALICE, BOB, a2.clone(), THEN_MS + 2_500, ""),
        ],
    );
    put(
        &mut world,
        CAROL,
        BOB,
        &[letter(
            CAROL,
            BOB,
            c1.clone(),
            THEN_MS + 1_000,
            &"long ".repeat(30),
        )],
    );
    assert_eq!(
        badge(&mut world, BOB),
        Badge {
            count: 3,
            notices: vec![
                // The newest first. (2^20 = 1,048,576.)
                notice(
                    (THEN_MS + 2_500) * 1_048_576 + 0xabcde,
                    ALICE,
                    "",
                    &a2,
                    THEN + 2
                ),
                // The subject cut to 80 characters.
                notice(
                    (THEN_MS + 1_000) * 1_048_576 + 0x00001,
                    CAROL,
                    &"long ".repeat(16),
                    &c1,
                    THEN + 1
                ),
                notice(
                    THEN_MS * 1_048_576 + 0x10203,
                    ALICE,
                    "Lunch on Friday",
                    &a1,
                    THEN
                ),
            ],
        }
    );
    // Nobody else's: carol has none, and alice's own letters are not hers to be told of.
    assert_eq!(badge(&mut world, CAROL), Badge::default());
    assert_eq!(badge(&mut world, ALICE), Badge::default());
}

#[test]
fn a_letter_that_could_not_be_opened_is_not_counted() {
    let mut world = World::with(&[ALICE, BOB, CAROL]);
    let mine = id([1, 2, 3], 1);
    put(
        &mut world,
        ALICE,
        BOB,
        &[letter(ALICE, BOB, mine.clone(), THEN_MS, "For you")],
    );
    // In carol's file for bob: a letter sealed to ALICE's key, which bob's vault opens nothing of.
    put(
        &mut world,
        CAROL,
        ALICE,
        &[letter(
            CAROL,
            ALICE,
            id([9, 9, 9], 2),
            THEN_MS + 5,
            "Not for bob",
        )],
    );
    let stray = world
        .files
        .remove(&(CAROL.to_string(), format!("to/{ALICE}")))
        .unwrap();
    world
        .files
        .insert((CAROL.to_string(), format!("to/{BOB}")), stray);
    world.notices.insert((BOB.to_string(), CAROL.to_string()));
    let value = badge(&mut world, BOB);
    assert_eq!(value.count, 1);
    assert_eq!(
        value.notices,
        [notice(
            THEN_MS * 1_048_576 + 0x01020,
            ALICE,
            "For you",
            &mine,
            THEN
        )]
    );
    // (And the inbox says so: one opened, one not.)
    let inbox = inbox_again(&mut world, BOB);
    assert_eq!((inbox.letters.len(), inbox.unopened), (1, 1));
}

#[test]
fn badge_changed_is_raised_at_each_read_that_finds_another_value_and_when_a_letter_is_opened() {
    let mut world = World::with(&[ALICE, BOB]);
    let (first, second) = (id([0, 0, 0x10], 1), id([0, 0, 0x20], 2));
    let one = letter(ALICE, BOB, first.clone(), THEN_MS, "One");
    put(&mut world, ALICE, BOB, &[one.clone()]);
    let n1 = notice(THEN_MS * 1_048_576 + 1, ALICE, "One", &first, THEN);
    let n2 = notice((THEN_MS + 1) * 1_048_576 + 2, ALICE, "Two", &second, THEN);

    // THE VIEW READS THE INBOX: the account's first value is said.
    world.inbox(BOB);
    assert_eq!(
        world.raised,
        [Badge {
            count: 1,
            notices: vec![n1.clone()]
        }]
    );
    // Read again with nothing new: nothing is said.
    world.raised.clear();
    inbox_again(&mut world, BOB);
    assert_eq!(world.raised, []);
    // A second letter is in alice's file. Nothing tells the plugin: the badge is as of the last read.
    put(
        &mut world,
        ALICE,
        BOB,
        &[one, letter(ALICE, BOB, second.clone(), THEN_MS + 1, "Two")],
    );
    assert_eq!(badge_again(&mut world, BOB).count, 1);
    assert_eq!(world.raised, []);
    // THE NEXT READ finds it: the whole new value is said, once.
    inbox_again(&mut world, BOB);
    assert_eq!(
        world.raised,
        [Badge {
            count: 2,
            notices: vec![n2.clone(), n1.clone()]
        }]
    );
    // THE PERSON OPENS ONE: it waits no longer. Nothing was read for it.
    world.raised.clear();
    let before = reads(&world);
    world
        .again(BOB, "mark_read", psio::to_pssz(&(hex(&first),)))
        .unwrap();
    assert_eq!(
        world.raised,
        [Badge {
            count: 1,
            notices: vec![n2.clone()]
        }]
    );
    assert_eq!(reads(&world), before);
    // Opened a second time: nothing is said.
    world.raised.clear();
    world
        .again(BOB, "mark_read", psio::to_pssz(&(hex(&first),)))
        .unwrap();
    assert_eq!(world.raised, []);
    // What `badge` answers is what was last said, and asking says nothing.
    assert_eq!(
        badge_again(&mut world, BOB),
        Badge {
            count: 1,
            notices: vec![n2.clone()]
        }
    );
    assert_eq!(world.raised, []);
    // The other one opened: no badge.
    world
        .again(BOB, "mark_read", psio::to_pssz(&(hex(&second),)))
        .unwrap();
    assert_eq!(world.raised, [Badge::default()]);
    // A LETTER OPENED ON THIS DEVICE EARLIER is not one of the count for a module started new.
    assert_eq!(badge(&mut world, BOB), Badge::default());
}

#[test]
fn the_inbox_is_read_once_for_the_badge_and_not_again() {
    let mut world = World::with(&[ALICE, BOB]);
    put(
        &mut world,
        ALICE,
        BOB,
        &[letter(ALICE, BOB, id([0, 0, 0x10], 1), THEN_MS, "One")],
    );
    // A module started new holds nothing of bob: it reads his inbox, once, in one ask of his vault.
    assert_eq!(badge(&mut world, BOB).count, 1);
    assert_eq!((reads(&world), world.count("vault bob")), (1, 1));
    assert_eq!(world.count("tx") + world.count("write"), 0);
    // Asked again, and again: answered from what is held. Nothing is read.
    world.log.clear();
    assert_eq!(badge_again(&mut world, BOB).count, 1);
    assert_eq!(badge_again(&mut world, BOB).count, 1);
    assert_eq!(world.log, Vec::<String>::new());
    assert_eq!(world.raised, [], "an answer is not an event");
}

#[test]
fn a_badge_is_answered_to_mails_own_view_and_nothing_is_read_for_anybody_else() {
    let mut world = World::with(&[ALICE, BOB]);
    put(
        &mut world,
        ALICE,
        BOB,
        &[letter(ALICE, BOB, id([0, 0, 0x10], 1), THEN_MS, "One")],
    );
    for (from, origin) in [
        ("tokens/view", "tokens"),
        ("tokens/view", APP),
        ("tokens", "tokens"),
        ("tokens", APP),
        ("mail/view", "homepage"),
    ] {
        let answer = world.call_from(BOB, from, origin, "badge", psio::to_pssz(&()));
        assert!(answer.is_err(), "{from} on a page of {origin}");
        assert_eq!(
            world.log,
            Vec::<String>::new(),
            "{from} on a page of {origin}"
        );
    }
    // Nobody signed in: no badge, and nothing is asked.
    assert_eq!(badge(&mut world, ""), Badge::default());
    assert_eq!(world.log, Vec::<String>::new());
}

#[test]
fn another_account_is_never_told_what_was_held_of_the_one_before() {
    let mut world = World::with(&[ALICE, BOB, CAROL]);
    let (bobs, carols) = (id([0, 0, 0x10], 1), id([0, 0, 0x20], 2));
    put(
        &mut world,
        ALICE,
        BOB,
        &[letter(ALICE, BOB, bobs.clone(), THEN_MS, "For bob")],
    );
    put(
        &mut world,
        ALICE,
        CAROL,
        &[letter(ALICE, CAROL, carols.clone(), THEN_MS, "For carol")],
    );
    assert_eq!(badge(&mut world, BOB).count, 1);
    // CAROL SIGNS IN to the same module. Her badge is of her own inbox, read now.
    world.sign_in(CAROL);
    world.log.clear();
    let hers = badge_again(&mut world, CAROL);
    assert_eq!(
        hers,
        Badge {
            count: 1,
            notices: vec![notice(
                THEN_MS * 1_048_576 + 2,
                ALICE,
                "For carol",
                &carols,
                THEN
            )]
        }
    );
    assert_eq!((reads(&world), world.count("vault carol")), (1, 1));
    // Nobody signs in after her: nothing is answered of anybody.
    world.sign_in("");
    assert_eq!(badge_again(&mut world, ""), Badge::default());
    // BOB AGAIN: what was held of him is gone (it was read before carol's turn), so it is read again.
    world.sign_in(BOB);
    world.log.clear();
    assert_eq!(badge_again(&mut world, BOB).count, 1);
    assert_eq!(reads(&world), 1);
    // No value of one account was ever raised while the other was signed in: nothing was raised at all.
    assert_eq!(world.raised, []);
}

#[test]
fn with_the_vault_locked_the_plugin_knows_nothing_and_reads_when_it_is_asked_next() {
    let mut world = World::with(&[ALICE, BOB]);
    put(
        &mut world,
        ALICE,
        BOB,
        &[letter(ALICE, BOB, id([0, 0, 0x10], 1), THEN_MS, "One")],
    );
    world.vault_locked = true;
    assert_eq!(badge(&mut world, BOB), Badge::default());
    // Nothing was kept of the read that failed: unlocked, the next ask reads.
    world.vault_locked = false;
    let value = badge_again(&mut world, BOB);
    assert_eq!(value.count, 1);
    // (The views were answered "nothing" before: they are told the value that is answered now.)
    assert_eq!(world.raised, [value]);
    world.raised.clear();
    // A view's read that fails changes nothing of what is held, and says nothing.
    world.vault_locked = true;
    assert!(world.again(BOB, "inbox", psio::to_pssz(&())).is_err());
    assert_eq!(badge_again(&mut world, BOB).count, 1);
    assert_eq!(world.raised, []);
}

#[test]
fn the_eight_newest_are_told_and_all_are_counted() {
    let mut world = World::with(&[ALICE, BOB]);
    // Ten letters, a second apart, the file's order not the order of their times.
    let order = [4u8, 9, 0, 7, 2, 5, 1, 8, 3, 6];
    let all: Vec<Letter> = order
        .iter()
        .map(|n| {
            letter(
                ALICE,
                BOB,
                id([0, 0, 0], *n),
                THEN_MS + u64::from(*n) * 1_000,
                &format!("Letter {n}"),
            )
        })
        .collect();
    put(&mut world, ALICE, BOB, &all);
    let value = badge(&mut world, BOB);
    assert_eq!(value.count, 10);
    assert_eq!(
        value
            .notices
            .iter()
            .map(|notice| notice.text.as_str())
            .collect::<Vec<_>>(),
        [
            "Letter 9", "Letter 8", "Letter 7", "Letter 6", "Letter 5", "Letter 4", "Letter 3",
            "Letter 2"
        ]
    );
    assert_eq!(
        value
            .notices
            .iter()
            .map(|notice| notice.at)
            .collect::<Vec<_>>(),
        [
            THEN + 9,
            THEN + 8,
            THEN + 7,
            THEN + 6,
            THEN + 5,
            THEN + 4,
            THEN + 3,
            THEN + 2
        ]
    );
}

#[test]
fn two_letters_that_would_have_one_id_are_one_notice_and_two_of_the_count() {
    let mut world = World::with(&[ALICE, BOB]);
    // One time, and ids that begin alike (the same first twenty bits).
    let (low, high) = (id([0xaa, 0xbb, 0xc1], 1), id([0xaa, 0xbb, 0xc2], 2));
    put(
        &mut world,
        ALICE,
        BOB,
        &[
            letter(ALICE, BOB, high.clone(), THEN_MS, "The other"),
            letter(ALICE, BOB, low.clone(), THEN_MS, "The one"),
        ],
    );
    let value = badge(&mut world, BOB);
    assert_eq!(value.count, 2);
    // The one whose place reads first: the same on every device, whatever the file's order.
    assert_eq!(
        value.notices,
        [notice(
            THEN_MS * 1_048_576 + 0xaabbc,
            ALICE,
            "The one",
            &low,
            THEN
        )]
    );
}

#[test]
fn a_letter_that_says_a_time_no_clock_has_reached_is_told_with_that_time() {
    let mut world = World::with(&[ALICE, BOB]);
    // Its sender's word, far ahead: the plugin cannot know the chain's time, so it says what the letter
    // says, and the reader holds the notice back. A time past what `at` holds is the last it holds.
    let (ahead, far) = (id([0, 0, 0x10], 1), id([0, 0, 0x20], 2));
    put(
        &mut world,
        ALICE,
        BOB,
        &[
            letter(ALICE, BOB, ahead.clone(), 4_102_444_800_000, "From 2100"),
            letter(
                ALICE,
                BOB,
                far.clone(),
                5_000_000_000_000_000,
                "From nowhen",
            ),
        ],
    );
    let value = badge(&mut world, BOB);
    assert_eq!(
        value,
        Badge {
            count: 2,
            notices: vec![
                notice(
                    18_446_744_073_708_503_040 + 2,
                    ALICE,
                    "From nowhen",
                    &far,
                    u32::MAX
                ),
                notice(
                    4_102_444_800_000 * 1_048_576 + 1,
                    ALICE,
                    "From 2100",
                    &ahead,
                    4_102_444_800
                ),
            ],
        }
    );
}
