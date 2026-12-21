//! Teams' badge: how far the person has read each conversation (kept by
//! the plugin, on the device), what the plugin answers `badge` with, and
//! each place it raises `badge_changed`.
//!
//! The teammates here write with their own devices and their own keys.
//! Where a test must know a message to the last bit (its id, the time it
//! says), a pen of the test's writes it into the teammate's file
//! (`World::rewrite`, `World::rewrite_direct`).

mod common;
use common::*;
use psibase_client_plugin::badge::{Badge, Notice};
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::names::AccountNumber;
use std::collections::BTreeSet;
use teams_client_plugin::api::{Line, NewMessage, NewPicture};
use teams_client_plugin::fold::StoredChannel;

/// Who plays: the person whose badge it is, and two teammates.
struct Cast {
    me: &'static str,
    bobby: &'static str,
    carol: &'static str,
}

/// EVERY TEST IS PLAYED TWICE. An account is compared by its NUMBER, never
/// by its text: once the person signed in (and a teammate) has a name that
/// IS its number's text, and once a name too long to be held in a number,
/// whose number is made from it another way.
const CASTS: [Cast; 2] = [
    Cast {
        me: "alice-4821",
        bobby: "bobby-7302",
        carol: "carol-5503",
    },
    Cast {
        me: "alexandra-whitfield-4821",
        bobby: "bartholomew-quince-7302",
        carol: "carol-5503",
    },
];
/// Somebody who is in no team.
const DANA: &str = "dana-6614";

fn each(play: impl Fn(&Cast)) {
    for cast in &CASTS {
        eprintln!("played with {} signed in", cast.me);
        play(cast);
    }
}

/// A time `n` minutes after the devices' clocks begin.
fn minute(n: u64) -> u64 {
    START_MS + n * 60_000
}

/// The first moment of the year 2100, and what a notice says of it (seconds).
const YEAR_2100_MS: u64 = 4_102_444_800_000;
const YEAR_2100: u32 = 4_102_444_800;

/// The conversation with a teammate alone, as a view names it.
fn to(account: &str) -> String {
    format!("@{account}")
}

/// A message's id that begins with `first` (five hex digits: the twenty
/// bits a notice's id takes of it) and is no other message's.
fn id(first: &str, n: u8) -> String {
    assert_eq!(first.len(), 5);
    format!("{first}{}", format!("{n:x}").repeat(27))
}

/// The id of a notice about a message: the time the message says, in
/// milliseconds, then the first twenty bits of its id.
fn id_of(line: &Line) -> u64 {
    (line.at_ms << 20) | u64::from_str_radix(&line.id[..5], 16).unwrap()
}

/// The notice about `line` of `conversation`.
fn notice(line: &Line, title: &str, text: &str, team: &str, conversation: &str) -> Notice {
    Notice {
        id: id_of(line),
        title: title.to_string(),
        text: text.to_string(),
        path: format!("/?team={team}&open={conversation}"),
        at: u32::try_from(line.at_ms / 1000).unwrap(),
    }
}

fn of(count: u32, notices: &[&Notice]) -> Badge {
    Badge {
        count,
        notices: notices.iter().map(|notice| (*notice).clone()).collect(),
    }
}

/// The badge, as the app's own view is answered it.
fn badge(peer: &Peer) -> Badge {
    peer.call("badge", ())
}

/// Every `badge_changed` the plugin raised since this was last asked, as
/// the event's packed arguments.
fn raised_packed(peer: &Peer) -> Vec<Vec<u8>> {
    peer.take_events()
        .into_iter()
        .filter(|(event, _)| event == "badge_changed")
        .map(|(_, body)| body)
        .collect()
}

/// Every value the plugin raised as `badge_changed` since this was last
/// asked, in order.
fn raised(peer: &Peer) -> Vec<Badge> {
    raised_packed(peer)
        .iter()
        .map(|body| {
            psio::from_pssz::<teams_client_plugin::api::events::api::args::badge_changed>(body)
                .unwrap()
                .badge
        })
        .collect()
}

/// How many messages wait in each conversation of the team, as the page's
/// lists say it: a set (the order they come in is not the test's).
fn waiting(peer: &Peer, team: &str) -> BTreeSet<(String, u32)> {
    peer.unread(team)
        .into_iter()
        .map(|unread| (unread.conversation, unread.count))
        .collect()
}

fn set(all: &[(&str, u32)]) -> BTreeSet<(String, u32)> {
    all.iter()
        .map(|(conversation, count)| (conversation.to_string(), *count))
        .collect()
}

fn ids(lines: &[Line]) -> Vec<String> {
    lines.iter().map(|line| line.id.clone()).collect()
}

/// The plugin is started again on the person's device.
fn again(world: &World, peer: Peer) -> Peer {
    let user = peer.user.clone();
    drop(peer);
    world.device(&user)
}

struct Scene {
    world: World,
    me: Peer,
    bobby: Peer,
    carol: Peer,
    team: String,
}

/// The person made the team "Garden" with a channel "plans" beside its
/// first one ("general"); bobby and carol joined. Everybody's device runs.
fn garden(cast: &Cast) -> Scene {
    let world = World::new();
    let me = world.device(cast.me);
    // (Signed in with no team: the account's first value is said, and nothing waits.)
    assert_eq!(raised(&me), [Badge::default()]);
    let team = me.create_team("Garden");
    me.create_channel(&team, "plans");
    me.invite(&team, cast.bobby);
    me.invite(&team, cast.carol);
    let bobby = world.device(cast.bobby);
    assert_eq!(bobby.join(cast.me), team);
    let carol = world.device(cast.carol);
    assert_eq!(carol.join(cast.me), team);
    assert_eq!(raised(&me), []);
    Scene {
        world,
        me,
        bobby,
        carol,
        team,
    }
}

#[test]
fn the_count_is_the_conversations_addressed_to_the_person_and_each_has_one_notice() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            carol,
            team,
        } = garden(cast);
        bobby.write(
            minute(1),
            &team,
            &to(cast.me),
            says("Are you in on Friday?"),
        );
        let direct = bobby.write(
            minute(2),
            &team,
            &to(cast.me),
            says("And bring the map\nthe big one"),
        );
        carol.write(minute(3), &team, "general", says("Morning all"));
        let named = carol.write(
            minute(4),
            &team,
            "plans",
            mentioning("Can you look at this?", &[cast.me]),
        );
        carol.write(minute(5), &team, "plans", says("Never mind the rest"));
        // (What the person wrote themselves waits for nobody, whoever it names.)
        me.write(
            minute(6),
            &team,
            "general",
            mentioning("A note to myself", &[cast.me]),
        );

        // THE PLUGIN IS STARTED: every team is read once, and what waits is said once, whole. The channel
        // where nobody named the person is not one of the count; the one where carol did has a notice about
        // THAT message, not about the newest; the conversation with bobby is one, whatever it holds.
        let asked = world.asked();
        let me = again(&world, me);
        let in_plans = notice(
            &named,
            &format!("{} in Garden", cast.carol),
            "Can you look at this?",
            &team,
            "plans",
        );
        let from_bobby = notice(
            &direct,
            cast.bobby,
            "And bring the map",
            &team,
            &to(cast.bobby),
        );
        let whole = of(2, &[&in_plans, &from_bobby]);
        assert_eq!(raised(&me), [whole.clone()]);
        assert_eq!(badge(&me), whole);

        // INSIDE TEAMS every conversation says how many messages wait in it, named or not.
        assert_eq!(
            waiting(&me, &team),
            set(&[("general", 1), ("plans", 2), (&to(cast.bobby), 2)])
        );
        assert_eq!(raised(&me), []);

        // WHAT WAS ASKED FOR ALL OF THAT, since the plugin started. Of the device: how far the person read,
        // once for each conversation somebody else wrote in (three: carol wrote nothing to the person
        // alone), however often the badge and the lists are asked for. Of Files: nothing "from the person
        // to themselves".
        let since = world.asked_since(asked);
        assert_eq!(
            since.iter().filter(|what| *what == "get Marks").count(),
            3,
            "{since:?}"
        );
        let to_self = format!("read {} d/{team}/{}/0", cast.me, cast.me);
        assert!(!since.contains(&to_self), "{since:?}");
    });
}

#[test]
fn what_the_person_viewed_waits_no_more_and_the_device_keeps_how_far_they_read() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let with_bobby = to(cast.bobby);
        let first = bobby.write(
            minute(1),
            &team,
            &to(cast.me),
            says("Are you in on Friday?"),
        );
        let second = bobby.write(minute(2), &team, &to(cast.me), says("And bring the map"));
        assert!(me.heard(cast.bobby));
        let about_second = notice(&second, cast.bobby, "And bring the map", &team, &with_bobby);
        assert_eq!(raised(&me), [of(1, &[&about_second])]);
        assert_eq!(
            ids(&me.lines(&team, &with_bobby)),
            [first.id.clone(), second.id.clone()]
        );

        // SEEN AS FAR AS THE FIRST: the conversation still waits, with the same notice, so nothing is said.
        assert!(me.mark_read(&team, &with_bobby, &first.id));
        assert_eq!(raised(&me), []);
        assert_eq!(waiting(&me, &team), set(&[(&with_bobby, 1)]));
        // SEEN WHOLE.
        assert!(me.mark_read(&team, &with_bobby, &second.id));
        assert_eq!(raised(&me), [Badge::default()]);
        assert_eq!(badge(&me), Badge::default());
        assert_eq!(waiting(&me, &team), set(&[]));

        // AGAIN; as far as an earlier line; as far as a line that is not there: nothing new was read.
        assert!(!me.mark_read(&team, &with_bobby, &second.id));
        assert!(!me.mark_read(&team, &with_bobby, &first.id));
        assert!(!me.mark_read(&team, &with_bobby, &id("00000", 0)));
        // The person answers, and the view draws as far as their own line: that reads nothing either.
        let own = me.write(minute(2) + 1, &team, &with_bobby, says("I am in"));
        assert!(!me.mark_read(&team, &with_bobby, &own.id));
        assert_eq!(raised(&me), []);
        assert_eq!(badge(&me), Badge::default());

        // THE PLUGIN IS STARTED AGAIN: what was read stays read, and what bobby writes after that waits.
        let me = again(&world, me);
        assert_eq!(raised(&me), [Badge::default()]);
        let third = bobby.write(minute(3), &team, &to(cast.me), says("See you there"));
        assert!(me.refresh(&team));
        let about_third = notice(&third, cast.bobby, "See you there", &team, &with_bobby);
        assert_eq!(raised(&me), [of(1, &[&about_third])]);
        assert_eq!(waiting(&me, &team), set(&[(&with_bobby, 1)]));

        // ANOTHER DEVICE OF THE PERSON'S, where Teams was never opened: how far they read is kept on the
        // device, so there all three wait.
        let phone = world.device_named(cast.me, "phone");
        assert_eq!(raised(&phone), [of(1, &[&about_third])]);
        assert_eq!(waiting(&phone, &team), set(&[(&with_bobby, 3)]));
    });
}

#[test]
fn a_channel_is_one_of_the_count_only_while_a_message_not_viewed_names_the_person() {
    each(|cast| {
        let Scene {
            me,
            bobby,
            carol,
            team,
            ..
        } = garden(cast);
        // TALK THAT NAMES NOBODY: it waits inside Teams, and the icon says nothing.
        carol.write(minute(1), &team, "general", says("Morning all"));
        assert!(me.refresh(&team));
        assert_eq!(raised(&me), []);
        assert_eq!(badge(&me), Badge::default());
        assert_eq!(waiting(&me, &team), set(&[("general", 1)]));

        // THE PERSON IS NAMED, and something that names nobody follows.
        let named = carol.write(
            minute(2),
            &team,
            "general",
            mentioning("Can you open the gate?", &[cast.me, cast.bobby]),
        );
        carol.write(minute(3), &team, "general", says("It sticks a little"));
        assert!(me.refresh(&team));
        let about = notice(
            &named,
            &format!("{} in Garden", cast.carol),
            "Can you open the gate?",
            &team,
            "general",
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);

        // SOMEBODY ELSE IS NAMED: that is not the person's.
        bobby.write(
            minute(4),
            &team,
            "general",
            mentioning("Carol, thank you", &[cast.carol]),
        );
        assert!(me.refresh(&team));
        assert_eq!(raised(&me), []);

        // SEEN AS FAR AS THE MESSAGE THAT NAMES THEM: the two after it still wait inside Teams, and the
        // channel is not one of the count any more.
        assert!(me.mark_read(&team, "general", &named.id));
        assert_eq!(raised(&me), [Badge::default()]);
        assert_eq!(waiting(&me, &team), set(&[("general", 2)]));
    });
}

#[test]
fn a_messages_time_is_held_against_its_own_authors_earlier_word_and_nobody_elses() {
    each(|cast| {
        let Scene {
            me,
            bobby,
            carol,
            team,
            ..
        } = garden(cast);
        let in_general = |line: &Line, who: &str, text: &str| {
            notice(line, &format!("{who} in Garden"), text, &team, "general")
        };
        let b1 = bobby.write(
            minute(10),
            &team,
            "general",
            mentioning("One for you", &[cast.me]),
        );
        assert!(me.refresh(&team));
        assert_eq!(
            raised(&me),
            [of(1, &[&in_general(&b1, cast.bobby, "One for you")])]
        );
        assert!(me.mark_read(&team, "general", &b1.id));
        assert_eq!(raised(&me), [Badge::default()]);

        // CAROL'S CLOCK IS AN HOUR BEHIND: her message says a time before what the person has viewed, and
        // it waits all the same. Its notice says the time SHE says.
        let c1 = carol.write(
            minute(10) - 3_600_000,
            &team,
            "general",
            mentioning("And one from me", &[cast.me]),
        );
        assert!(me.refresh(&team));
        assert_eq!(
            raised(&me),
            [of(1, &[&in_general(&c1, cast.carol, "And one from me")])]
        );
        // (The view draws it above bobby's. Seen as far as the newest line, it is read.)
        assert_eq!(
            ids(&me.lines(&team, "general")),
            [c1.id.clone(), b1.id.clone()]
        );
        assert!(me.mark_read(&team, "general", &b1.id));
        assert_eq!(raised(&me), [Badge::default()]);

        // BOBBY'S CLOCK SAYS THE YEAR 2100. The notice says what the message says (the plugin has no way to
        // know the chain's time): the reader holds it back.
        let b2 = bobby.write(
            YEAR_2100_MS,
            &team,
            "general",
            mentioning("From far ahead", &[cast.me]),
        );
        assert!(me.refresh(&team));
        let far = in_general(&b2, cast.bobby, "From far ahead");
        assert_eq!(far.at, YEAR_2100);
        assert_eq!(raised(&me), [of(1, &[&far])]);
        assert!(me.mark_read(&team, "general", &b2.id));
        assert_eq!(raised(&me), [Badge::default()]);

        // WHAT HE WRITES AFTER THAT, his clock right again, is behind his own earlier word: it does not wait.
        bobby.write(
            minute(20),
            &team,
            "general",
            mentioning("Did you get that?", &[cast.me]),
        );
        assert!(me.refresh(&team));
        assert_eq!(raised(&me), []);
        assert_eq!(waiting(&me, &team), set(&[]));
        // WHAT CAROL WRITES is held against her own word only: it waits.
        let c2 = carol.write(
            minute(21) - 3_600_000,
            &team,
            "general",
            mentioning("I did", &[cast.me]),
        );
        assert!(me.refresh(&team));
        assert_eq!(
            raised(&me),
            [of(1, &[&in_general(&c2, cast.carol, "I did")])]
        );
    });
}

#[test]
fn a_notice_says_who_wrote_by_the_name_they_gave_and_what_they_wrote_in_one_line() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            carol,
            team,
        } = garden(cast);
        world.shared(|world| {
            world
                .names
                .insert(cast.bobby.to_string(), "Bob Stone".to_string())
        });
        // A picture and no words.
        let picture = bobby.write(
            minute(1),
            &team,
            &to(cast.me),
            NewMessage {
                pictures: vec![NewPicture {
                    name: "gate.png".to_string(),
                    mime: "image/png".to_string(),
                    width: 4,
                    height: 3,
                    bytes: vec![1, 2, 3],
                }],
                ..NewMessage::default()
            },
        );
        // More than a notice holds, in letters that are two bytes each.
        let long = carol.write(minute(2), &team, &to(cast.me), says(&"é".repeat(100)));
        // Lines with nothing in them before the first words (no view of this app sends that: the pen).
        world.rewrite(cast.carol, &team, |stored| {
            stored.entries.push(entry(
                &id("5eed0", 1),
                "plans",
                minute(3),
                "\n   \n  Look at this  \nand at that",
                &[cast.me],
            ))
        });
        let gate = bobby.write(
            minute(4),
            &team,
            "general",
            mentioning("The gate is open", &[cast.me]),
        );

        // BEFORE ANYBODY'S NAME WAS READ a teammate is shown by their account.
        let me = again(&world, me);
        let whole = |bob: &str| {
            let in_general = notice(
                &gate,
                &format!("{bob} in Garden"),
                "The gate is open",
                &team,
                "general",
            );
            let in_plans = Notice {
                id: (minute(3) << 20) | 0x5eed0,
                title: format!("{} in Garden", cast.carol),
                text: "Look at this".to_string(),
                path: format!("/?team={team}&open=plans"),
                at: 1_800_000_180,
            };
            let from_carol = notice(&long, cast.carol, &"é".repeat(80), &team, &to(cast.carol));
            let from_bobby = notice(&picture, bob, "Picture", &team, &to(cast.bobby));
            of(4, &[&in_general, &in_plans, &from_carol, &from_bobby])
        };
        assert_eq!(raised(&me), [whole(cast.bobby)]);

        // THE TEAMMATES' NAMES ARE READ (the page asks for them): the notices say the name bobby gave.
        assert!(me.names(&team));
        assert_eq!(raised(&me), [whole("Bob Stone")]);
        assert_eq!(badge(&me), whole("Bob Stone"));
    });
}

#[test]
fn the_badge_is_said_when_a_look_at_the_teammates_files_finds_it_another_and_only_then() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let with_bobby = to(cast.bobby);
        // NOTHING NEW, the first time the teammates' files are looked at and the second.
        me.refresh(&team);
        assert!(!me.refresh(&team));
        assert_eq!(raised(&me), []);

        // BOBBY'S OPEN PAGE SAID "I WROTE SOMETHING". The person never opened the conversation with him:
        // what he wrote to them is found all the same.
        let first = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        assert!(me.heard(cast.bobby));
        let about_first = notice(&first, cast.bobby, "Are you there?", &team, &with_bobby);
        assert_eq!(raised(&me), [of(1, &[&about_first])]);

        // Heard again, looked again: the value that was said is not said again. One look asks ONCE whether
        // what bobby wrote to the person is still what is held (the id of its folder, in the one question
        // for every conversation's), and reads none of it again.
        assert!(me.heard(cast.bobby));
        let asked = world.asked();
        me.refresh(&team);
        assert_eq!(raised(&me), []);
        let from_bobby = format!("{}:d/{team}/{}", cast.bobby, cast.me);
        let since = world.asked_since(asked);
        let questions = since
            .iter()
            .filter(|asked| asked.starts_with("ids ") && asked.contains(&from_bobby))
            .count();
        let reads = since
            .iter()
            .filter(|asked| !asked.starts_with("ids ") && asked.contains(" d/"))
            .count();
        assert_eq!((questions, reads), (1, 0), "{since:?}");

        // ANOTHER MESSAGE IN THE SAME CONVERSATION: still one conversation, and another notice.
        let second = bobby.write(minute(2), &team, &to(cast.me), says("Hello?"));
        assert!(me.refresh(&team));
        let about_second = notice(&second, cast.bobby, "Hello?", &team, &with_bobby);
        assert_eq!(raised(&me), [of(1, &[&about_second])]);
    });
}

#[test]
fn what_a_teammate_wrote_to_the_person_is_found_when_the_page_lists_the_team() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let line = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        // (The page's list of the team asks how much waits in each conversation: no conversation was opened.)
        assert_eq!(waiting(&me, &team), set(&[(&to(cast.bobby), 1)]));
        let about = notice(&line, cast.bobby, "Are you there?", &team, &to(cast.bobby));
        assert_eq!(raised(&me), [of(1, &[&about])]);
    });
}

#[test]
fn a_teammates_note_is_taken_under_the_text_of_their_number_alone_and_the_persons_own_is_not() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        // The sender's text is whatever the carrier hands the page. The text of an account's number alone is
        // its name where the number gives the name back, and `#` and thirteen characters where it does not:
        // for such an account that is another text than the name the members' files say, and a note is its
        // sender's under either.
        let text_of = |account: &str| AccountNumber::new(number(account)).text();
        let line = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        assert!(me.heard(&text_of(cast.bobby)));
        let about = notice(&line, cast.bobby, "Are you there?", &team, &to(cast.bobby));
        assert_eq!(raised(&me), [of(1, &[&about])]);

        // THE PERSON'S OWN NOTE (another page of theirs said it), under either text: not taken, and
        // nothing is read again.
        let asked = world.asked();
        assert!(!me.heard(&text_of(cast.me)));
        assert!(!me.heard(cast.me));
        assert_eq!(world.asked_since(asked), Vec::<String>::new());
        // SOMEBODY WHO IS IN NO TEAM OF THE PERSON'S, and a sender that is no account: not taken, even
        // where a member's file names somebody a member whose name is no account's either.
        world.rewrite(cast.bobby, &team, |stored| {
            stored.members.push("Not An Account".to_string())
        });
        me.refresh(&team);
        let asked = world.asked();
        assert!(!me.heard(&text_of(DANA)));
        assert!(!me.heard("Not An Account"));
        assert_eq!(world.asked_since(asked), Vec::<String>::new());
    });
}

#[test]
fn a_notices_id_and_time_are_the_messages_own_word_to_the_last_bit() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // A message that says a time no notice can say: later than a notice's seconds hold, and five
        // milliseconds past the 44 bits its id has for them. Its notice says the last time one can say
        // (not the five milliseconds that are left when the rest is cut off).
        world.rewrite(cast.bobby, &team, |stored| {
            stored.entries.push(entry(
                &id("fffff", 1),
                "general",
                (1 << 44) + 5,
                "The end of time",
                &[cast.me],
            ));
            stored.entries.push(entry(
                &id("abcde", 1),
                "plans",
                minute(7) + 250,
                "Seven minutes in",
                &[cast.me],
            ));
        });
        // A message whose id is not what this app gives one (too short to take twenty bits from): the
        // time it says is all of its notice's id.
        world.rewrite(cast.carol, &team, |stored| {
            stored.channels.push(StoredChannel {
                id: "odd".to_string(),
                name: "odd".to_string(),
                about: String::new(),
                at_ms: minute(1),
            });
            stored
                .entries
                .push(entry("ab", "odd", minute(5), "An odd one", &[cast.me]));
        });
        let me = again(&world, me);
        let last = Notice {
            id: u64::MAX,
            title: format!("{} in Garden", cast.bobby),
            text: "The end of time".to_string(),
            path: format!("/?team={team}&open=general"),
            at: u32::MAX,
        };
        let seven = Notice {
            id: ((START_MS + 420_250) << 20) | 0xabcde,
            title: format!("{} in Garden", cast.bobby),
            text: "Seven minutes in".to_string(),
            path: format!("/?team={team}&open=plans"),
            at: 1_800_000_420,
        };
        let odd = Notice {
            id: (START_MS + 300_000) << 20,
            title: format!("{} in Garden", cast.carol),
            text: "An odd one".to_string(),
            path: format!("/?team={team}&open=odd"),
            at: 1_800_000_300,
        };
        assert_eq!(raised(&me), [of(3, &[&last, &seven, &odd])]);
    });
}

#[test]
fn two_messages_that_would_make_one_id_are_one_notice_and_the_badge_stands() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // Whoever writes in two of the person's conversations chooses both messages' times and ids.
        world.rewrite(cast.bobby, &team, |stored| {
            stored.entries.push(entry(
                &id("abcde", 1),
                "plans",
                minute(7),
                "Two",
                &[cast.me],
            ));
            stored.entries.push(entry(
                &id("abcde", 2),
                "general",
                minute(7),
                "One",
                &[cast.me],
            ));
        });
        let me = again(&world, me);
        let one = Notice {
            id: (minute(7) << 20) | 0xabcde,
            title: format!("{} in Garden", cast.bobby),
            text: "One".to_string(),
            path: format!("/?team={team}&open=general"),
            at: 1_800_000_420,
        };
        // BOTH CONVERSATIONS WAIT, and of the two notices the same one stays wherever it is worked out.
        assert_eq!(raised(&me), [of(2, &[&one])]);
        assert_eq!(badge(&me), of(2, &[&one]));

        // The one that stayed is viewed: the other's notice is there.
        assert!(me.mark_read(&team, "general", &id("abcde", 2)));
        let two = Notice {
            text: "Two".to_string(),
            path: format!("/?team={team}&open=plans"),
            ..one.clone()
        };
        assert_eq!(raised(&me), [of(1, &[&two])]);
    });
}

#[test]
fn a_channel_under_a_name_this_app_gives_no_channel_cannot_take_the_badge_away() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let direct = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        // A member's file can call a channel anything: a name no address can hold, one that would read
        // as another conversation's place, one longer than a place may be.
        let long = "c".repeat(300);
        for (n, name) in ["a\u{7}b", "a&open=general", long.as_str()]
            .into_iter()
            .enumerate()
        {
            world.rewrite(cast.bobby, &team, |stored| {
                stored.channels.push(StoredChannel {
                    id: name.to_string(),
                    name: "plans".to_string(),
                    about: String::new(),
                    at_ms: minute(2),
                });
                stored.entries.push(entry(
                    &id("bad00", n as u8 + 1),
                    name,
                    minute(3),
                    "Hello",
                    &[cast.me],
                ));
            });
        }
        // And it can name anybody a member: for a name that is no account's, nothing is asked of Files.
        world.rewrite(cast.bobby, &team, |stored| {
            stored.members.push("Not An Account".to_string())
        });
        let asked = world.asked();
        let me = again(&world, me);
        let about = notice(
            &direct,
            cast.bobby,
            "Are you there?",
            &team,
            &to(cast.bobby),
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);
        assert_eq!(badge(&me), of(1, &[&about]));
        let for_no_account: Vec<String> = world
            .asked_since(asked)
            .into_iter()
            .filter(|what| what.contains("Not An Account"))
            .collect();
        assert_eq!(for_no_account, Vec::<String>::new());
    });
}

#[test]
fn an_answer_that_is_only_in_its_thread_does_not_wait_and_one_also_sent_to_the_conversation_does() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let root = me.write(minute(1), &team, "general", says("Who has the keys?"));
        // BOBBY ANSWERS IN THE THREAD, naming the person: the conversation itself does not show that.
        bobby.write(
            minute(2),
            &team,
            "general",
            NewMessage {
                parent: root.id.clone(),
                ..mentioning("I do", &[cast.me])
            },
        );
        assert!(me.refresh(&team));
        assert_eq!(raised(&me), []);
        assert_eq!(waiting(&me, &team), set(&[]));

        // AN ANSWER ALSO SENT TO THE CONVERSATION waits like any message there.
        let also = bobby.write(
            minute(3),
            &team,
            "general",
            NewMessage {
                parent: root.id.clone(),
                also: true,
                ..mentioning("They are on the hook", &[cast.me])
            },
        );
        assert!(me.refresh(&team));
        let about = notice(
            &also,
            &format!("{} in Garden", cast.bobby),
            "They are on the hook",
            &team,
            "general",
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);
        assert_eq!(waiting(&me, &team), set(&[("general", 1)]));
    });
}

#[test]
fn a_change_of_how_long_messages_are_kept_is_no_message_and_does_not_wait() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        // (In a conversation of two, either may change it: the view draws a line that says so.)
        bobby.set_history(minute(1), &team, &to(cast.me), 365);
        assert!(me.heard(cast.bobby));
        assert_eq!(me.lines(&team, &to(cast.bobby)).len(), 1);
        assert_eq!(raised(&me), []);
        assert_eq!(badge(&me), Badge::default());
        assert_eq!(waiting(&me, &team), set(&[]));
    });
}

#[test]
fn a_team_joined_while_the_plugin_runs_says_what_waits_in_it_when_it_is_first_read() {
    each(|cast| {
        let world = World::new();
        let bobby = world.device(cast.bobby);
        let team = bobby.create_team("Garden");
        bobby.invite(&team, cast.me);
        let named = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("Welcome", &[cast.me]),
        );
        let me = world.device(cast.me);
        assert_eq!(raised(&me), [Badge::default()]);
        assert_eq!(me.join(cast.bobby), team);
        assert_eq!(raised(&me), []);
        // The page draws the team it was given: its members' files are read.
        me.team(&team);
        let about = notice(
            &named,
            &format!("{} in Garden", cast.bobby),
            "Welcome",
            &team,
            "general",
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);
    });
}

/// Bobby makes seven channels and names the person in each, and writes to
/// them alone, all with a clock that says the year 2100; carol wrote to
/// them a minute after the devices' clocks began. Every message has the id
/// and the time the test gives it. The answer: the conversation with
/// carol, and the eight of bobby's, newest first.
fn eight_from_the_future(cast: &Cast, scene: &Scene) -> (Notice, Vec<Notice>) {
    let Scene {
        world,
        bobby,
        carol,
        team,
        ..
    } = scene;
    carol.write(minute(1), team, &to(cast.me), says("Lunch on Friday?"));
    world.rewrite_direct(cast.carol, cast.me, team, |entries| {
        *entries = vec![entry(
            &id("ca401", 1),
            "",
            minute(1),
            "Lunch on Friday?",
            &[],
        )]
    });
    let from_carol = Notice {
        id: (minute(1) << 20) | 0xca401,
        title: cast.carol.to_string(),
        text: "Lunch on Friday?".to_string(),
        path: format!("/?team={team}&open={}", to(cast.carol)),
        at: 1_800_000_060,
    };
    bobby.write(minute(1), team, &to(cast.me), says("x"));
    world.rewrite_direct(cast.bobby, cast.me, team, |entries| {
        *entries = vec![entry(&id("b0b00", 1), "", YEAR_2100_MS, "Urgent", &[])]
    });
    let mut far = vec![Notice {
        id: (YEAR_2100_MS << 20) | 0xb0b00,
        title: cast.bobby.to_string(),
        text: "Urgent".to_string(),
        path: format!("/?team={team}&open={}", to(cast.bobby)),
        at: YEAR_2100,
    }];
    world.rewrite(cast.bobby, team, |stored| {
        for n in 1..=7u64 {
            let name = format!("far-{n}");
            stored.channels.push(StoredChannel {
                id: name.clone(),
                name: name.clone(),
                about: String::new(),
                at_ms: minute(1),
            });
            stored.entries.push(entry(
                &id("b0b00", n as u8 + 1),
                &name,
                YEAR_2100_MS + n * 1000,
                "Urgent",
                &[cast.me],
            ));
            far.insert(
                0,
                Notice {
                    id: ((YEAR_2100_MS + n * 1000) << 20) | 0xb0b00,
                    title: format!("{} in Garden", cast.bobby),
                    text: "Urgent".to_string(),
                    path: format!("/?team={team}&open={name}"),
                    at: YEAR_2100 + n as u32,
                },
            );
        }
    });
    (from_carol, far)
}

#[test]
fn eight_messages_that_say_a_year_that_has_not_come_take_every_notice_and_the_count_stands() {
    each(|cast| {
        let scene = garden(cast);
        let (from_carol, far) = eight_from_the_future(cast, &scene);
        let Scene {
            world, me, team, ..
        } = scene;
        // NINE CONVERSATIONS WAIT, and the eight notices are the eight that say the latest times: carol's
        // is not among them. (The reader holds all eight back: see the page's test of what Home shows.)
        let me = again(&world, me);
        let all: Vec<&Notice> = far.iter().collect();
        assert_eq!(raised(&me), [of(9, &all)]);

        // The person opens the conversation with bobby and sees it: one fewer waits, and carol's notice
        // is among the eight.
        let drawn = me.lines(&team, &to(cast.bobby));
        assert!(me.mark_read(&team, &to(cast.bobby), &drawn.last().unwrap().id));
        let mut now: Vec<&Notice> = far[..7].iter().collect();
        now.push(&from_carol);
        assert_eq!(raised(&me), [of(8, &now)]);
    });
}

#[test]
fn while_the_persons_vault_is_locked_nothing_is_known_and_nothing_is_said() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let line = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        drop(me);
        // The person's list of teams is a box only their vault opens.
        let device = world.device_with(cast.me, |host| host.locked = true);
        assert_eq!(raised(&device), []);
        assert_eq!(badge(&device), Badge::default());
        assert_eq!(raised(&device), []);

        // UNLOCKED: as soon as the list of teams opens, what waits in them is looked for and said.
        device.on(|host| host.locked = false);
        assert_eq!(device.teams().len(), 1);
        let about = notice(&line, cast.bobby, "Are you there?", &team, &to(cast.bobby));
        assert_eq!(raised(&device), [of(1, &[&about])]);
        assert_eq!(badge(&device), of(1, &[&about]));
    });
}

#[test]
fn another_account_signed_in_on_the_device_has_its_own_badge_and_its_own_reading() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let (person, carol) = (cast.me, cast.carol);
        let both = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("The gate is open", &[cast.me, cast.carol]),
        );
        assert!(me.refresh(&team));
        let about = notice(
            &both,
            &format!("{} in Garden", cast.bobby),
            "The gate is open",
            &team,
            "general",
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);
        assert!(me.mark_read(&team, "general", &both.id));
        assert_eq!(raised(&me), [Badge::default()]);

        // DANA, who is in no team, starts the app ON THE SAME DEVICE: an instance of her own, as a host makes
        // one for each account. Nothing of the person's is hers.
        let dana = world.device_named(DANA, person);
        assert_eq!(dana.teams(), []);
        assert_eq!(badge(&dana), Badge::default());
        assert_eq!(raised(&dana), [Badge::default()]);

        // CAROL, who is in the team, on the same device: the message names her too, and what the person
        // read on this device is not read for her.
        let hers = world.device_named(carol, person);
        assert_eq!(hers.teams().len(), 1);
        assert_eq!(badge(&hers), of(1, &[&about]));
        assert_eq!(raised(&hers), [of(1, &[&about])]);

        // THE PERSON'S OWN READING IS STILL THEIRS: in their instance, and when it is started again.
        assert_eq!(badge(&me), Badge::default());
        drop(me);
        let me = world.device(person);
        assert_eq!(me.teams().len(), 1);
        assert_eq!(badge(&me), Badge::default());
        assert_eq!(raised(&me), [Badge::default()]);
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn what_was_begun_for_the_account_before_is_neither_kept_nor_carried_on_for_the_next() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        drop(me);
        // The plugin is started, and its first question is not answered yet: the person's list of teams as
        // it is stored; then that list as their vault opens it.
        for unanswered in [("ipfs", "app_read"), (HOST, "app_decap")] {
            let device = world.device_with(cast.me, move |host| host.park = Some(unanswered));
            assert_eq!(raised(&device), []);

            // DANA IS SIGNED IN: her badge is said at once, whatever still waits for the account before.
            device.on(|host| host.sign_in(DANA));
            assert_eq!(raised(&device), [Badge::default()]);

            // THE ANSWER FOR THE ACCOUNT BEFORE ARRIVES: its teams are not dana's, and none of them is read.
            let asked = world.asked();
            device.on(|host| host.release());
            assert_eq!(device.teams(), []);
            assert_eq!(world.asked_since(asked), Vec::<String>::new());
            assert_eq!(raised(&device), []);
            assert_eq!(badge(&device), Badge::default());
        }
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn a_read_that_ends_after_another_account_was_signed_in_changes_nothing_of_theirs() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let carol = cast.carol;
        drop(me);
        // The person's plugin is started; its question about the members' folders is not answered yet.
        let device = world.device_with(cast.me, |host| host.park = Some(("ipfs", "app_ids_of")));
        assert_eq!(raised(&device), []);
        // After that bobby names carol.
        let named = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("Carol, the gate", &[cast.carol]),
        );

        // CAROL IS SIGNED IN: the team is read whole for her.
        device.on(move |host| host.sign_in(carol));
        let about = notice(
            &named,
            &format!("{} in Garden", cast.bobby),
            "Carol, the gate",
            &team,
            "general",
        );
        assert_eq!(raised(&device), [of(1, &[&about])]);

        // THE ANSWER THE ACCOUNT BEFORE WAITED FOR ARRIVES: the folders as they were BEFORE he wrote. What
        // carol holds is not that.
        device.on(|host| host.release());
        assert_eq!(raised(&device), []);
        assert_eq!(badge(&device), of(1, &[&about]));
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn the_account_signed_in_is_told_nothing_before_its_own_first_read_is_whole() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let carol = cast.carol;
        let named = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("Carol, the gate", &[cast.carol]),
        );
        drop(me);
        let device = world.device_with(cast.me, |host| host.park = Some(("ipfs", "app_read_of")));
        // CAROL IS SIGNED IN while the first read of the account before waits, and hers waits too.
        device.on(move |host| {
            host.park = Some(("ipfs", "app_read_of"));
            host.sign_in(carol)
        });
        assert_eq!(raised(&device), []);
        let question = device.on(|host| host.begin("badge", psio::to_pssz(&())));

        // THE READ OF THE ACCOUNT BEFORE ENDS. It is not carol's first read: nothing is said, her page's
        // question is not answered, and nothing more is read of what that account began.
        let asked = world.asked();
        device.on(|host| host.release_first());
        assert_eq!(raised(&device), []);
        assert_eq!(device.on(move |host| host.answered(question)), None);
        let read: Vec<String> = world
            .asked_since(asked)
            .into_iter()
            .filter(|what| what.contains(" d/"))
            .collect();
        assert_eq!(read, Vec::<String>::new());

        // HER OWN ENDS.
        device.on(|host| host.release());
        let about = notice(
            &named,
            &format!("{} in Garden", cast.bobby),
            "Carol, the gate",
            &team,
            "general",
        );
        assert_eq!(raised(&device), [of(1, &[&about])]);
        assert_eq!(
            device.on(move |host| host.answered(question)),
            Some(Ok(psio::to_pssz(&of(1, &[&about]))))
        );
    });
}

#[test]
fn the_badge_is_answered_and_said_when_every_team_was_read_once_and_not_before() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let line = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        drop(me);
        // The plugin is started; its read of a teammate's file is not answered yet.
        let device = world.device_with(cast.me, |host| host.park = Some(("ipfs", "app_read_of")));
        assert_eq!(raised(&device), []);
        let question = device.on(|host| host.begin("badge", psio::to_pssz(&())));
        assert_eq!(device.on(move |host| host.answered(question)), None);

        device.on(|host| host.release());
        let whole = of(
            1,
            &[&notice(
                &line,
                cast.bobby,
                "Are you there?",
                &team,
                &to(cast.bobby),
            )],
        );
        assert_eq!(
            device.on(move |host| host.answered(question)),
            Some(Ok(psio::to_pssz(&whole)))
        );
        assert_eq!(raised(&device), [whole]);
    });
}

#[test]
fn another_page_of_the_persons_on_the_device_read_it_and_this_one_says_so_at_its_next_look() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let with_bobby = to(cast.bobby);
        let line = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        let about = notice(&line, cast.bobby, "Are you there?", &team, &with_bobby);
        assert!(me.heard(cast.bobby));
        assert_eq!(raised(&me), [of(1, &[&about])]);

        // A SECOND PAGE on the same device (an instance of the plugin of its own): the person reads there.
        let other = world.device_named(cast.me, cast.me);
        assert_eq!(raised(&other), [of(1, &[&about])]);
        assert!(other.mark_read(&team, &with_bobby, &line.id));
        assert_eq!(raised(&other), [Badge::default()]);

        // THE FIRST PAGE LOOKS AGAIN (nothing new in anybody's files): how far the person read is asked of
        // the device again, and the badge is said.
        assert!(!me.refresh(&team));
        assert_eq!(raised(&me), [Badge::default()]);
    });
}

#[test]
fn a_page_that_saw_less_never_takes_back_what_another_page_of_the_persons_read() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let with_bobby = to(cast.bobby);
        let first = bobby.write(minute(1), &team, &to(cast.me), says("One"));
        bobby.write(minute(2), &team, &to(cast.me), says("Two"));
        let third = bobby.write(minute(3), &team, &to(cast.me), says("Three"));
        let about = notice(&third, cast.bobby, "Three", &team, &with_bobby);
        assert!(me.heard(cast.bobby));
        assert_eq!(raised(&me), [of(1, &[&about])]);

        // A second page on the device sees all three.
        let other = world.device_named(cast.me, cast.me);
        assert!(other.mark_read(&team, &with_bobby, &third.id));

        // THE FIRST PAGE, which still holds "nothing read", sees as far as the first message. The device
        // holds further: it is not written, and this page knows now how far the person read.
        let asked = world.asked();
        assert!(me.mark_read(&team, &with_bobby, &first.id));
        let written: Vec<String> = world
            .asked_since(asked)
            .into_iter()
            .filter(|what| what.starts_with("apply"))
            .collect();
        assert_eq!(written, Vec::<String>::new());
        assert_eq!(raised(&me), [Badge::default()]);

        // The plugin is started again: nothing waits.
        let me = again(&world, me);
        assert_eq!(raised(&me), [Badge::default()]);
    });
}

#[test]
fn two_pages_that_write_how_far_the_person_read_at_one_time_lose_neither() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            carol,
            team,
        } = garden(cast);
        let b = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("One for you", &[cast.me]),
        );
        let c = carol.write(
            minute(2),
            &team,
            "general",
            mentioning("And one from me", &[cast.me]),
        );
        assert!(me.refresh(&team));
        let about = notice(
            &c,
            &format!("{} in Garden", cast.carol),
            "And one from me",
            &team,
            "general",
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);

        // ANOTHER PAGE OF THE PERSON'S ON THIS DEVICE (a second instance of the plugin: it opens the
        // device's one store) has seen the channel whole. What it wrote is taken off the device again
        // here, and put back at the worst moment below.
        let before = world.shared(|world| world.tables_of(cast.me, cast.me).tables.clone());
        let other = world.device_named(cast.me, cast.me);
        assert!(other.mark_read(&team, "general", &c.id));
        drop(other);
        let theirs = world.shared(|world| {
            std::mem::replace(&mut world.tables_of(cast.me, cast.me).tables, before)
        });

        // THIS PAGE has seen as far as bobby's message. It read what the device holds (nothing), and
        // BEFORE ITS WRITE IS APPLIED the other page's is: this page's write is refused, it reads again,
        // and what the device holds in the end is both.
        me.on(move |host| {
            host.meanwhile = Some(Box::new(move |store| store.tables = theirs));
        });
        assert!(me.mark_read(&team, "general", &b.id));
        assert_eq!(raised(&me), [Badge::default()]);
        // The plugin is started again: nothing waits.
        let me = again(&world, me);
        assert_eq!(raised(&me), [Badge::default()]);
    });
}

#[test]
fn a_page_whose_write_was_refused_writes_what_it_saw_over_the_less_that_another_page_wrote() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            carol,
            team,
        } = garden(cast);
        let b = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("One for you", &[cast.me]),
        );
        let c = carol.write(
            minute(2),
            &team,
            "general",
            mentioning("And one from me", &[cast.me]),
        );
        assert!(me.refresh(&team));
        let about = notice(
            &c,
            &format!("{} in Garden", cast.carol),
            "And one from me",
            &team,
            "general",
        );
        assert_eq!(raised(&me), [of(1, &[&about])]);

        // ANOTHER PAGE OF THE PERSON'S ON THIS DEVICE has seen as far as bobby's message. What it wrote
        // is taken off the device again here, and put back at the worst moment below.
        let before = world.shared(|world| world.tables_of(cast.me, cast.me).tables.clone());
        let other = world.device_named(cast.me, cast.me);
        assert!(other.mark_read(&team, "general", &b.id));
        drop(other);
        let theirs = world.shared(|world| {
            std::mem::replace(&mut world.tables_of(cast.me, cast.me).tables, before)
        });

        // THIS PAGE has seen the channel whole. It read what the device holds (nothing), and BEFORE ITS
        // WRITE IS APPLIED the other page's is: this page's write is refused. IT DOES NOT GIVE WAY to
        // the less that is there: it reads again and writes what it saw.
        me.on(move |host| {
            host.meanwhile = Some(Box::new(move |store| store.tables = theirs));
        });
        assert!(me.mark_read(&team, "general", &c.id));
        assert_eq!(raised(&me), [Badge::default()]);
        // The plugin is started again: THE DEVICE HOLDS IT, nothing waits.
        let me = again(&world, me);
        assert_eq!(raised(&me), [Badge::default()]);
    });
}

#[test]
fn where_the_devices_store_does_not_open_the_badge_is_not_said_and_is_said_once_it_opens() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let with_bobby = to(cast.bobby);
        let line = bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        assert!(me.heard(cast.bobby));
        // THE PERSON READ IT, and the device holds that.
        assert!(me.mark_read(&team, &with_bobby, &line.id));
        drop(me);

        // AT THIS START THE DEVICE GIVES NOTHING: the store's sealed secret cannot be read from it. How
        // far the person read is only there, so THE BADGE IS NOT SAID: neither "one waits" (as if
        // nothing had been read) nor "nothing waits".
        let me = world.device_with(cast.me, |host| host.failing = Some((HOST, "table_get")));
        assert_eq!(raised(&me), []);

        // THE DEVICE ANSWERS AGAIN, and the person looks (nothing new in anybody's files): what the
        // device holds is found, nothing waits, and that is said.
        me.on(|host| host.failing = None);
        assert!(!me.refresh(&team));
        assert_eq!(raised(&me), [Badge::default()]);
    });
}

/// One play of what a page (and Home) is handed, as text: the answer to
/// `badge` when the page starts, and each `badge_changed` after it, read
/// by the plugin's own declared shape. Every message has the id and the
/// time the test gives it; the team's id, which is new at each play, is
/// replaced by `TEAM`.
const TEAM: &str = "00112233445566778899aabbccddeeff";

fn as_a_page_is_handed_it(cast: &Cast) -> String {
    use psio::pssz::schema_ir::Schema;
    use psio::pssz_dynamic::json::pssz_to_json;
    let schema: Schema = psio::from_pssz(&teams_client_plugin::__schema()).unwrap();
    let method = schema
        .interfaces
        .iter()
        .filter(|interface| !interface.name.ends_with(".events"))
        .find_map(|interface| interface.funcs.iter().find(|func| func.name == "badge"))
        .expect("the plugin declares `badge`");
    let answer = |packed: &[u8]| {
        pssz_to_json::<psio::IJson>(&schema, method.result.as_ref().unwrap(), packed)
            .unwrap()
            .0
    };
    let arguments = schema
        .get("teams.events.badge_changed")
        .expect("the plugin declares `badge_changed` among its events");
    let event = |packed: &[u8]| {
        pssz_to_json::<psio::IJson>(&schema, arguments, packed)
            .unwrap()
            .0
    };

    // THE FIRST PLAY: bobby wrote to the person; carol named them in a channel; bobby named them in
    // another with a clock that says the year 2100.
    let Scene {
        world,
        me,
        bobby,
        carol,
        team,
    } = garden(cast);
    bobby.write(minute(1), &team, &to(cast.me), says("x"));
    world.rewrite_direct(cast.bobby, cast.me, &team, |entries| {
        *entries = vec![entry(
            &id("b0b01", 1),
            "",
            minute(1),
            "Are you in on Friday?",
            &[],
        )]
    });
    world.rewrite(cast.carol, &team, |stored| {
        stored.entries.push(entry(
            &id("ca401", 1),
            "plans",
            minute(2),
            "Can you look at this?",
            &[cast.me],
        ))
    });
    world.rewrite(cast.bobby, &team, |stored| {
        stored.entries.push(entry(
            &id("b0b02", 1),
            "general",
            YEAR_2100_MS,
            "From far ahead",
            &[cast.me],
        ))
    });
    let me = again(&world, me);
    let first = answer(&me.on(|host| host.raw("badge", psio::to_pssz(&())).unwrap()));
    assert_eq!(raised_packed(&me).len(), 1);
    // Carol writes to the person; then the person sees the channel carol named them in.
    carol.write(minute(3), &team, &to(cast.me), says("x"));
    world.rewrite_direct(cast.carol, cast.me, &team, |entries| {
        *entries = vec![entry(&id("ca402", 1), "", minute(3), "Lunch?", &[])]
    });
    assert!(me.heard(cast.carol));
    assert!(me.mark_read(&team, "plans", &id("ca401", 1)));
    let then: Vec<String> = raised_packed(&me)
        .iter()
        .map(|packed| event(packed))
        .collect();
    assert_eq!(then.len(), 2);

    // THE SECOND PLAY: eight messages that say a year that has not come.
    let scene = garden(cast);
    eight_from_the_future(cast, &scene);
    let far = again(&scene.world, scene.me);
    let eight = answer(&far.on(|host| host.raw("badge", psio::to_pssz(&())).unwrap()));

    format!(
        "{{\n\"account\":\"{}\",\n\"teams\":[{{\"id\":\"{TEAM}\",\"name\":\"Garden\"}}],\n\"first\":{},\n\"then\":[\n{}\n],\n\"eight\":{}\n}}",
        cast.me,
        first.replace(&team, TEAM),
        then.join(",\n").replace(&team, TEAM),
        eight.replace(&scene.team, TEAM),
    )
}

#[test]
fn what_a_page_is_handed_is_the_played_file_the_pages_test_of_home_reads() {
    // (`tests/badge.test.mjs` hands this file to the stand-in for Home: what is asserted there is of what
    // the plugin really says, because this test holds the file to it.)
    let plays: Vec<String> = CASTS.iter().map(as_a_page_is_handed_it).collect();
    let played = format!("{{\"plays\":[\n{}\n]}}\n", plays.join(",\n"));
    assert_eq!(played, include_str!("../../tests/data/badge-played.json"));
}

#[test]
fn the_badge_is_answered_to_teams_own_view_and_to_nobody_else() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        bobby.write(minute(1), &team, &to(cast.me), says("Are you there?"));
        assert!(me.heard(cast.bobby));
        assert_eq!(badge(&me).count, 1);
        // NOT THE LANDING PAGE, not another app's plugin, not another app's view.
        for (origin, from) in [("www", "www"), ("shop", "shop"), ("shop", "shop/view")] {
            let refused = me.on(move |host| {
                let question = host.begin_from(origin, from, "badge", psio::to_pssz(&()));
                host.answered(question)
            });
            assert_eq!(
                refused,
                Some(Err("this is for the app's own page".to_string()))
            );
        }
    });
}
