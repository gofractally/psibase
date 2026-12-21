//! Teams' live queries (`live(query)`): what an open query is answered,
//! what is read for it and when, and each place it is answered again.
//!
//! The teammates here write with their own devices and their own keys.
//! Where a test must write what no plugin of this app writes (an account
//! under the text of its number, a message of any size), a pen of the
//! test's writes it into the teammate's file (`World::rewrite`).

mod common;
use common::*;
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::live::{Live, MAX_ITEM_BYTES};
use psibase_client_plugin::names::AccountNumber;
use psio::JsonValue;
use std::sync::{Arc, Mutex};
use teams_client_plugin::api::live::{LAST_RANGE, NOT_SIGNED_IN, TOO_MUCH};
use teams_client_plugin::api::{
    Channel, Found, History, Line, NewMessage, Person, Picture, Reaction, Session, Team, TeamRef,
    Thread, Unread,
};
use teams_client_plugin::fold::DAY_MS;

/// Who plays: the person whose page it is, and two teammates.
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
/// Somebody who is in no team until a test says so.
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

/// The conversation with a teammate alone, as a view names it.
fn to(account: &str) -> String {
    format!("@{account}")
}

/// The text of an account's NUMBER alone: the name itself where the name
/// is its number's text, else `#` and thirteen characters.
fn numbered(account: &str) -> String {
    AccountNumber::from_text(account).unwrap().text()
}

/// An answer in the thread of the line `parent`.
fn answering(parent: &str, words: &str) -> NewMessage {
    NewMessage {
        parent: parent.to_string(),
        ..says(words)
    }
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
    let team = me.create_team("Garden");
    me.create_channel(&team, "plans");
    me.invite(&team, cast.bobby);
    me.invite(&team, cast.carol);
    let bobby = world.device(cast.bobby);
    assert_eq!(bobby.join(cast.me), team);
    let carol = world.device(cast.carol);
    assert_eq!(carol.join(cast.me), team);
    Scene {
        world,
        me,
        bobby,
        carol,
        team,
    }
}

/// bobby made the team "Orchard", wrote "Welcome" in it and "Hi" to the
/// person alone, and invited them. The person's device runs, and they
/// joined just now: NOTHING OF THE TEAM IS HELD on it yet.
fn orchard(cast: &Cast) -> (World, Peer, Peer, String) {
    let world = World::new();
    let bobby = world.device(cast.bobby);
    let team = bobby.create_team("Orchard");
    bobby.write(minute(1), &team, "general", says("Welcome"));
    bobby.invite(&team, cast.me);
    bobby.write(minute(2), &team, &to(cast.me), says("Hi"));
    let me = world.device(cast.me);
    assert_eq!(me.join(cast.bobby), team);
    (world, me, bobby, team)
}

// ------------------------------------------------- an answer, read

// (Each of these fails AT THE LINE OF THE SCENE that asked: `track_caller`.)
#[track_caller]
fn member<'a>(of: &'a JsonValue, name: &str) -> &'a JsonValue {
    let Some(found) = of.find(name) else {
        panic!("no `{name}` in {of:?}")
    };
    found
}
#[track_caller]
fn text(of: &JsonValue, name: &str) -> String {
    let Some(found) = member(of, name).as_str() else {
        panic!("`{name}` is no text in {of:?}")
    };
    found.to_string()
}
#[track_caller]
fn uint(of: &JsonValue, name: &str) -> u64 {
    let Some(found) = member(of, name)
        .as_number()
        .and_then(|number| number.as_u64())
    else {
        panic!("`{name}` is no number in {of:?}")
    };
    found
}
#[track_caller]
fn flag(of: &JsonValue, name: &str) -> bool {
    let Some(found) = member(of, name).as_bool() else {
        panic!("`{name}` is no flag in {of:?}")
    };
    found
}
#[track_caller]
fn list<'a>(of: &'a JsonValue, name: &str) -> &'a [JsonValue] {
    let Some(found) = member(of, name).as_array() else {
        panic!("`{name}` is no list in {of:?}")
    };
    found
}
#[track_caller]
fn texts(of: &JsonValue, name: &str) -> Vec<String> {
    list(of, name)
        .iter()
        .map(|one| one.as_str().unwrap().to_string())
        .collect()
}
/// The member `name` of each of the list `of_list`.
#[track_caller]
fn each_text(of: &JsonValue, of_list: &str, name: &str) -> Vec<String> {
    list(of, of_list)
        .iter()
        .map(|one| text(one, name))
        .collect()
}

/// Every field of a line, as a query selects it.
const LINE: &str = "id author atMs text edited mentions \
    pictures { name mime author file width height } reactions { emoji by } \
    parent also saved threadCount threadLastMs threadPeople historyDays";
const HISTORY: &str = "days managers mayChange usedBytes pastLimit";

#[track_caller]
fn line_of(of: &JsonValue) -> Line {
    Line {
        id: text(of, "id"),
        author: text(of, "author"),
        at_ms: uint(of, "atMs"),
        text: text(of, "text"),
        edited: flag(of, "edited"),
        mentions: texts(of, "mentions"),
        pictures: list(of, "pictures")
            .iter()
            .map(|p| Picture {
                name: text(p, "name"),
                mime: text(p, "mime"),
                author: text(p, "author"),
                file: text(p, "file"),
                width: uint(p, "width") as u32,
                height: uint(p, "height") as u32,
            })
            .collect(),
        reactions: list(of, "reactions")
            .iter()
            .map(|r| Reaction {
                emoji: text(r, "emoji"),
                by: texts(r, "by"),
            })
            .collect(),
        parent: text(of, "parent"),
        also: flag(of, "also"),
        saved: flag(of, "saved"),
        thread_count: uint(of, "threadCount") as u32,
        thread_last_ms: uint(of, "threadLastMs"),
        thread_people: texts(of, "threadPeople"),
        history_days: member(of, "historyDays")
            .as_number()
            .map(|days| days.as_u64().unwrap() as u32),
    }
}
#[track_caller]
fn lines_of(of: &JsonValue, name: &str) -> Vec<Line> {
    list(of, name).iter().map(line_of).collect()
}
#[track_caller]
fn found_of(of: &JsonValue, name: &str) -> Vec<Found> {
    list(of, name)
        .iter()
        .map(|found| Found {
            conversation: text(found, "conversation"),
            line: line_of(member(found, "line")),
            last: Some(member(found, "last"))
                .filter(|last| !last.is_null())
                .map(line_of),
        })
        .collect()
}
#[track_caller]
fn thread_of(of: &JsonValue) -> Thread {
    Thread {
        root: line_of(member(of, "root")),
        replies: lines_of(of, "replies"),
    }
}
#[track_caller]
fn team_of(of: &JsonValue) -> Team {
    Team {
        id: text(of, "id"),
        name: text(of, "name"),
        people: list(of, "people")
            .iter()
            .map(|p| Person {
                account: text(p, "account"),
                name: text(p, "name"),
            })
            .collect(),
        channels: list(of, "channels")
            .iter()
            .map(|c| Channel {
                id: text(c, "id"),
                name: text(c, "name"),
                about: text(c, "about"),
            })
            .collect(),
        direct: texts(of, "direct"),
        unread_from: texts(of, "unreadFrom"),
    }
}
#[track_caller]
fn history_of(of: &JsonValue) -> History {
    History {
        days: uint(of, "days") as u32,
        managers: texts(of, "managers"),
        may_change: flag(of, "mayChange"),
        used_bytes: uint(of, "usedBytes"),
        past_limit: uint(of, "pastLimit") as u32,
    }
}
#[track_caller]
fn unread_of(of: &JsonValue, name: &str) -> Vec<Unread> {
    list(of, name)
        .iter()
        .map(|unread| Unread {
            conversation: text(unread, "conversation"),
            count: uint(unread, "count") as u32,
        })
        .collect()
}
/// What waits in each conversation, as an answer's `unread` says it.
#[track_caller]
fn waiting(of: &JsonValue) -> Vec<(String, u32)> {
    unread_of(of, "unread")
        .into_iter()
        .map(|unread| (unread.conversation, unread.count))
        .collect()
}
fn waits(all: &[(&str, u32)]) -> Vec<(String, u32)> {
    all.iter()
        .map(|(conversation, count)| (conversation.to_string(), *count))
        .collect()
}

/// One item of a live query, read: what it selects, and each field that
/// failed (the name it is selected under) with why.
struct Answer {
    data: JsonValue,
    failed: Vec<(String, String)>,
}

#[track_caller]
fn read(query: &Prepared, item: &Live) -> Answer {
    // EVERY ITEM SAYS SO: no block (the members' files are no rows of the chain), nothing of the person's on
    // its way, and NOT FOLLOWED: nothing tells the plugin that another member's file changed.
    assert_eq!((item.block, item.pending, item.followed), (0, false, false));
    let whole = query.read(&item.answer);
    let failed = whole
        .find("errors")
        .and_then(|errors| errors.as_array())
        .unwrap_or_default()
        .iter()
        .map(|error| {
            (
                list(error, "path")[0].as_str().unwrap().to_string(),
                text(error, "message"),
            )
        })
        .collect();
    Answer {
        data: member(&whole, "data").clone(),
        failed,
    }
}

/// The ONE item a live query was answered with since this was last asked.
#[track_caller]
fn one(peer: &Peer, query: &Prepared, request: u64) -> Answer {
    let items = peer.items(request);
    assert_eq!(items.len(), 1, "one item, and it is the answer");
    read(query, &items[0])
}

/// The query was not answered again since this was last asked.
#[track_caller]
fn none(peer: &Peer, request: u64) {
    assert_eq!(peer.items(request).len(), 0, "no item");
}

fn failures(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(field, why)| (field.to_string(), why.to_string()))
        .collect()
}

/// The parameters of a query that names a team.
fn of_team(team: &str) -> String {
    format!(r#"{{"team":"{team}"}}"#)
}

/// How often the world was asked exactly this, from its `since`th asking on.
fn times(world: &World, since: usize, what: &str) -> usize {
    world
        .asked_since(since)
        .iter()
        .filter(|asked| *asked == what)
        .count()
}

const LOCKED: &str = "vault-locked: your vault is locked on this device";

// ------------------------------------------- what the fields answer

#[test]
fn every_field_answers_what_the_call_of_its_name_answers_and_nobody_is_asked_for_what_is_held() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            carol,
            team,
        } = garden(cast);
        let general = || "general".to_string();
        let opening = bobby.write(minute(1), &team, "general", says("Morning"));
        carol.write(
            minute(2),
            &team,
            "general",
            answering(&opening.id, "Quiet answer"),
        );
        bobby.write(
            minute(3),
            &team,
            "general",
            NewMessage {
                also: true,
                ..answering(&opening.id, "Loud answer")
            },
        );
        let _: String = bobby.call(
            "edit",
            (
                team.clone(),
                general(),
                opening.id.clone(),
                "Good morning".to_string(),
            ),
        );
        me.write(
            minute(4),
            &team,
            "plans",
            mentioning("Look at this", &[cast.bobby]),
        );
        bobby.write(minute(5), &team, &to(cast.me), says("Are you there?"));
        me.write(minute(6), &team, &to(cast.bobby), says("Yes"));
        me.set_history(minute(7), &team, "plans", 30);
        world.shared(|world| {
            world
                .names
                .insert(cast.bobby.to_string(), "Bobby Tables".to_string());
            world.names.insert(cast.me.to_string(), "Allie".to_string());
        });
        me.refresh(&team);
        me.names(&team);
        let here = me.write(minute(8), &team, "general", answering(&opening.id, "Here"));
        let _: String = me.call(
            "react",
            (
                team.clone(),
                general(),
                opening.id.clone(),
                "+1".to_string(),
            ),
        );
        let _: String = me.call("save", (team.clone(), opening.id.clone(), true));

        let query = Prepared::new(&format!(
            "query($team: String!, $peer: String!, $root: String!) {{ \
               session {{ account name }} \
               teams {{ id name }} \
               team(team: $team) {{ id name people {{ account name }} \
                 channels {{ id name about }} direct unreadFrom }} \
               general: lines(team: $team, conversation: \"general\") {{ {LINE} }} \
               alone: lines(team: $team, conversation: $peer) {{ {LINE} }} \
               thread(team: $team, conversation: \"general\", root: $root) {{ \
                 root {{ {LINE} }} replies {{ {LINE} }} }} \
               threads(team: $team) {{ conversation line {{ {LINE} }} last {{ {LINE} }} }} \
               saved(team: $team) {{ conversation line {{ {LINE} }} last {{ {LINE} }} }} \
               unread(team: $team) {{ conversation count }} \
               plans: history(team: $team, conversation: \"plans\") {{ {HISTORY} }} \
               ours: history(team: $team, conversation: $peer) {{ {HISTORY} }} \
             }}"
        ));
        let before = world.asked();
        let request = me.open(query.request(&format!(
            r#"{{"team":"{team}","peer":"{}","root":"{}"}}"#,
            to(cast.bobby),
            opening.id
        )));
        let Answer { data, failed } = one(&me, &query, request);
        // NO FIELD FAILED, AND ALL OF IT WAS HELD: nobody was asked anything, not the device either.
        assert_eq!(
            (failed, world.asked_since(before)),
            (failures(&[]), Vec::<String>::new())
        );

        // WHAT EACH SAYS.
        let session = member(&data, "session");
        assert_eq!(
            (text(session, "account"), text(session, "name")),
            (cast.me.to_string(), "Allie".to_string())
        );
        assert_eq!(
            list(&data, "teams")
                .iter()
                .map(|t| TeamRef {
                    id: text(t, "id"),
                    name: text(t, "name"),
                })
                .collect::<Vec<_>>(),
            [TeamRef {
                id: team.clone(),
                name: "Garden".to_string()
            }]
        );
        // (The members are in the order of their accounts' numbers.)
        let mut people = [cast.me, cast.bobby, cast.carol];
        people.sort_by_key(|account| number(account));
        let said = team_of(member(&data, "team"));
        assert_eq!(
            said.people,
            people.map(|account| Person {
                account: account.to_string(),
                name: match account {
                    a if a == cast.bobby => "Bobby Tables",
                    a if a == cast.me => "Allie",
                    a => a,
                }
                .to_string(),
            })
        );
        assert_eq!(
            (
                said.channels
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect::<Vec<_>>(),
                said.direct.clone(),
                said.unread_from.clone()
            ),
            (
                vec!["general", "plans"],
                people
                    .iter()
                    .filter(|account| **account != cast.me)
                    .map(|account| account.to_string())
                    .collect::<Vec<_>>(),
                vec![]
            )
        );
        let shown = lines_of(&data, "general");
        assert_eq!(
            shown.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["Good morning", "Loud answer"]
        );
        assert_eq!(
            (
                shown[0].edited,
                shown[0].saved,
                shown[0].thread_count,
                shown[0].reactions.clone(),
                shown[1].also
            ),
            (
                true,
                true,
                3,
                vec![Reaction {
                    emoji: "+1".to_string(),
                    by: vec![cast.me.to_string()]
                }],
                true
            )
        );
        assert_eq!(each_text(&data, "alone", "text"), ["Are you there?", "Yes"]);
        let thread = thread_of(member(&data, "thread"));
        assert_eq!(
            (
                thread.root.id.clone(),
                thread
                    .replies
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>()
            ),
            (
                opening.id.clone(),
                vec!["Quiet answer", "Loud answer", "Here"]
            )
        );
        let threads = found_of(&data, "threads");
        assert_eq!(
            threads
                .iter()
                .map(|found| (
                    found.conversation.as_str(),
                    found.line.id.as_str(),
                    found.line.saved,
                    found.last.as_ref().map(|last| last.id.as_str())
                ))
                .collect::<Vec<_>>(),
            [("general", opening.id.as_str(), true, Some(here.id.as_str()))]
        );
        let saved = found_of(&data, "saved");
        assert_eq!(
            saved
                .iter()
                .map(|found| (
                    found.conversation.as_str(),
                    found.line.id.as_str(),
                    found.line.saved,
                    found.last.is_none()
                ))
                .collect::<Vec<_>>(),
            [("general", opening.id.as_str(), true, true)]
        );
        assert_eq!(
            waiting(&data),
            waits(&[("general", 2), (&to(cast.bobby), 1)])
        );
        let plans = history_of(member(&data, "plans"));
        assert_eq!(
            (
                plans.days,
                plans.managers.clone(),
                plans.may_change,
                plans.past_limit
            ),
            (30, vec![cast.me.to_string()], true, 0)
        );
        let ours = history_of(member(&data, "ours"));
        assert_eq!(
            (ours.days, ours.managers.clone(), ours.may_change),
            (0, vec![cast.me.to_string(), cast.bobby.to_string()], true)
        );

        // AND IT IS WHAT THE CALLS ANSWER, to the last field.
        let called: Session = me.call("session", ());
        assert_eq!(
            Session {
                account: text(session, "account"),
                name: text(session, "name")
            },
            called
        );
        assert_eq!(said, me.team(&team));
        assert_eq!(shown, me.lines(&team, "general"));
        assert_eq!(lines_of(&data, "alone"), me.lines(&team, &to(cast.bobby)));
        let called: Option<Thread> = me.call("thread", (team.clone(), general(), opening.id));
        assert_eq!(Some(thread), called);
        let called: Vec<Found> = me.call("threads", (team.clone(),));
        assert_eq!(threads, called);
        let called: Vec<Found> = me.call("saved", (team.clone(),));
        assert_eq!(saved, called);
        assert_eq!(unread_of(&data, "unread"), me.unread(&team));
        let called: History = me.call("history", (team.clone(), "plans".to_string()));
        assert_eq!(plans, called);
        let called: History = me.call("history", (team.clone(), to(cast.bobby)));
        assert_eq!(ours, called);
    });
}

#[test]
fn a_team_the_person_is_not_in_is_null_and_its_conversations_fail_and_a_line_that_is_not_there_is_null(
) {
    each(|cast| {
        let Scene { me, team, .. } = garden(cast);
        let query = Prepared::new(
            "query($team: String!, $other: String!) { \
               team(team: $other) { id } \
               lines(team: $other, conversation: \"general\") { id } \
               thread(team: $team, conversation: \"general\", root: \"nothing\") { root { id } } \
             }",
        );
        let other = "0".repeat(32);
        let request = me.open(query.request(&format!(r#"{{"team":"{team}","other":"{other}"}}"#)));
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(
            (
                failed,
                member(&data, "team").is_null(),
                member(&data, "lines").is_null(),
                member(&data, "thread").is_null()
            ),
            (
                failures(&[("lines", "you are not in that team")]),
                true,
                true,
                true
            )
        );
    });
}

#[test]
fn last_is_how_many_of_the_newest_lines_and_a_value_outside_one_to_five_hundred_fails_the_field() {
    each(|cast| {
        let Scene { me, team, .. } = garden(cast);
        for n in 1..=5 {
            me.write(minute(n), &team, "general", says(&n.to_string()));
        }
        let query = Prepared::new(
            "query($team: String!, $last: Int) { \
               lines(team: $team, conversation: \"general\", last: $last) { text } \
               all: lines(team: $team, conversation: \"general\") { text } \
             }",
        );
        let ask = |last: i32| {
            let request = me.open(query.request(&format!(r#"{{"team":"{team}","last":{last}}}"#)));
            one(&me, &query, request)
        };
        let all = ["1", "2", "3", "4", "5"];
        for (last, newest) in [
            (1, &all[4..]),
            (2, &all[3..]),
            (5, &all[..]),
            (500, &all[..]),
        ] {
            let Answer { data, failed } = ask(last);
            assert_eq!(failed, failures(&[]));
            assert_eq!(each_text(&data, "lines", "text"), newest, "last: {last}");
        }
        // OUTSIDE 1 TO 500 THE FIELD FAILS, with its reason: nothing is cut down silently. The field
        // beside it is answered, and without `last` that is what the call answers.
        for last in [0, 501, -1] {
            let Answer { data, failed } = ask(last);
            assert_eq!(
                (
                    failed,
                    member(&data, "lines").is_null(),
                    each_text(&data, "all", "text")
                ),
                (
                    failures(&[("lines", LAST_RANGE)]),
                    true,
                    me.lines(&team, "general")
                        .into_iter()
                        .map(|line| line.text)
                        .collect::<Vec<_>>()
                ),
                "last: {last}"
            );
        }
    });
}

#[test]
fn without_last_the_answer_is_the_newest_five_hundred_lines_as_the_calls_is() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // 503 LINES, in bobby's file: the test's pen writes them.
        world.rewrite(cast.bobby, &team, |stored| {
            for n in 1..=503u64 {
                stored.entries.push(entry(
                    &format!("n-{n}"),
                    "general",
                    START_MS + n,
                    &n.to_string(),
                    &[],
                ));
            }
        });
        me.refresh(&team);
        let query = Prepared::new(
            "query($team: String!) { \
               all: lines(team: $team, conversation: \"general\") { text } \
               most: lines(team: $team, conversation: \"general\", last: 500) { text } \
             }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(failed, failures(&[]));
        // THE NEWEST 500, the oldest of them first: the three oldest lines are in neither answer.
        let newest: Vec<String> = (4..=503).map(|n| n.to_string()).collect();
        assert_eq!(
            (
                each_text(&data, "all", "text"),
                each_text(&data, "most", "text")
            ),
            (newest.clone(), newest.clone())
        );
        // (The call of the page as it is answers the same lines.)
        assert_eq!(
            me.lines(&team, "general")
                .into_iter()
                .map(|line| line.text)
                .collect::<Vec<_>>(),
            newest
        );
    });
}

#[test]
fn an_answer_that_is_more_than_one_item_carries_fails_its_largest_fields_and_the_rest_is_whole() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        // TWELVE LINES OF A MILLION BYTES EACH, in bobby's file, EACH IN A PART OF ITS OWN: Files holds no
        // file of more than 1,048,576 bytes, so no line is longer than that, and an answer past what an
        // item carries comes of many parts. (A member's file is its owner's word, and no reader holds a
        // teammate to what this app lets a person type: the test's pen writes them.)
        const BIG: usize = 1_000_000;
        for n in 1..=12 {
            world.rewrite_part(cast.bobby, &team, n - 1, |stored| {
                stored.entries.push(entry(
                    &format!("big-{n}"),
                    "general",
                    minute(n as u64),
                    &"x".repeat(BIG),
                    &[],
                ));
            });
        }
        me.refresh(&team);
        // All twelve lines (12 MB), the newest five (5 MB), the newest nine (9 MB), and two fields that
        // are small: 26 MB, where an item carries 8 MiB.
        let query = Prepared::new(
            "query($team: String!) { \
               teams { name } \
               whole: lines(team: $team, conversation: \"general\") { id text } \
               five: lines(team: $team, conversation: \"general\", last: 5) { id text } \
               nine: lines(team: $team, conversation: \"general\", last: 9) { id text } \
               newest: lines(team: $team, conversation: \"general\", last: 1) { id } \
             }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let Answer { data, failed } = one(&me, &query, request);
        // THE LARGEST FIELD FAILS, in words a view can show, THEN THE NEXT LARGEST, UNTIL WHAT IS LEFT
        // FITS, and no field more than that. THE OTHERS ARE ANSWERED, AND WHOLE: no line is left out of
        // them and none is cut.
        assert_eq!(
            (
                failed,
                member(&data, "whole").is_null(),
                member(&data, "nine").is_null(),
                list(&data, "five")
                    .iter()
                    .map(|line| (text(line, "id"), text(line, "text").len()))
                    .collect::<Vec<_>>(),
                each_text(&data, "newest", "id"),
                each_text(&data, "teams", "name")
            ),
            (
                failures(&[("whole", TOO_MUCH), ("nine", TOO_MUCH)]),
                true,
                true,
                (8..=12)
                    .map(|n| (format!("big-{n}"), BIG))
                    .collect::<Vec<_>>(),
                vec!["big-12".to_string()],
                vec!["Garden".to_string()]
            )
        );
    });
}

#[test]
fn an_answer_that_fills_an_item_to_its_last_byte_is_sent_whole_and_one_byte_more_fails_the_field() {
    each(|cast| {
        let query = Prepared::new(
            "query($team: String!) { \
               teams { name } \
               lines(team: $team, conversation: \"general\") { text } \
             }",
        );
        // A team in whose channel bobby wrote eight lines of a million bytes each and a ninth of `size`
        // bytes, EACH IN A PART OF ITS OWN (Files holds no file of more than 1,048,576 bytes; the test's
        // pen writes them; each size is a scene of its own). The answer: the one item a query opened then
        // is answered with, and how the query ended, if it did.
        const BIG: usize = 1_000_000;
        let item_of = |size: usize| {
            let Scene {
                world, me, team, ..
            } = garden(cast);
            for n in 0..9 {
                let size = if n < 8 { BIG } else { size };
                world.rewrite_part(cast.bobby, &team, n, |stored| {
                    stored.entries.push(entry(
                        &format!("big-{n}"),
                        "general",
                        minute(n as u64 + 1),
                        &"x".repeat(size),
                        &[],
                    ));
                });
            }
            me.refresh(&team);
            let request = me.open(query.request(&of_team(&team)));
            let mut items = me.items(request);
            assert_eq!(items.len(), 1, "one item, and it is the answer");
            (items.remove(0), me.ended(request))
        };
        // A little under what an item carries: what is left of the item is how much longer the ninth
        // text that fills it is (an answer is a byte longer for each byte of a text).
        let under = MAX_ITEM_BYTES - 8 * BIG - 4096;
        let (item, _) = item_of(under);
        let full = under + (MAX_ITEM_BYTES - psio::to_pssz(&item).len());
        let lines = |last: usize| [vec![BIG; 8], vec![last]].concat();
        // FILLED TO ITS LAST BYTE, THE ITEM IS SENT, and the line in it is whole.
        let (item, _) = item_of(full);
        let size = psio::to_pssz(&item).len();
        let Answer { data, failed } = read(&query, &item);
        assert_eq!(
            (
                size,
                failed,
                list(&data, "lines")
                    .iter()
                    .map(|line| text(line, "text").len())
                    .collect::<Vec<_>>()
            ),
            (MAX_ITEM_BYTES, failures(&[]), lines(full))
        );
        // ONE BYTE MORE, AND THE FIELD FAILS: no item is sent cut, the query does not end, and the
        // field beside it is answered.
        let (item, ended) = item_of(full + 1);
        let Answer { data, failed } = read(&query, &item);
        assert_eq!(
            (
                failed,
                member(&data, "lines").is_null(),
                each_text(&data, "teams", "name"),
                ended
            ),
            (
                failures(&[("lines", TOO_MUCH)]),
                true,
                vec!["Garden".to_string()],
                None
            )
        );
    });
}

// ------------------------------------------- accounts, by their numbers

#[test]
fn the_persons_threads_are_found_by_their_accounts_number_under_either_of_its_texts() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            carol,
            team,
        } = garden(cast);
        // 1. bobby begins a thread that names the person BY NAME (as this app writes a mention).
        let named = bobby.write(
            minute(1),
            &team,
            "general",
            mentioning("By name", &[cast.me]),
        );
        carol.write(minute(2), &team, "general", answering(&named.id, "a"));
        // 2. Not theirs: carol begins, bobby answers, nobody names them.
        let other = carol.write(minute(3), &team, "general", says("Not theirs"));
        bobby.write(minute(4), &team, "general", answering(&other.id, "b"));
        // 3. One that names the person BY THE TEXT OF THEIR NUMBER ALONE. A mention is its writer's
        // word, and no plugin of this app writes that text: the test's pen does, in bobby's file.
        let by_number = "b".repeat(32);
        world.rewrite(cast.bobby, &team, |stored| {
            stored.entries.push(entry(
                &by_number,
                "general",
                minute(5),
                "By number",
                &[&numbered(cast.me)],
            ))
        });
        carol.write(minute(6), &team, "general", answering(&by_number, "c"));
        // 4. One the person began. 5. One they answered in.
        let begun = me.write(minute(7), &team, "general", says("Begun"));
        carol.write(minute(8), &team, "general", answering(&begun.id, "d"));
        let joined = carol.write(minute(9), &team, "general", says("Joined"));
        me.refresh(&team);
        me.write(minute(10), &team, "general", answering(&joined.id, "e"));

        let query = Prepared::new(
            "query($team: String!) { threads(team: $team) { conversation line { id } } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(failed, failures(&[]));
        let theirs = vec![named.id, by_number, begun.id, joined.id];
        assert_eq!(
            list(&data, "threads")
                .iter()
                .map(|found| text(member(found, "line"), "id"))
                .collect::<Vec<_>>(),
            theirs
        );
        // (The call of the page as it is finds the same.)
        let called: Vec<Found> = me.call("threads", (team.clone(),));
        assert_eq!(
            called
                .into_iter()
                .map(|found| found.line.id)
                .collect::<Vec<_>>(),
            theirs
        );
    });
}

#[test]
fn a_conversation_with_a_teammate_is_one_under_either_text_of_their_account_and_nobody_elses_is_none(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let hello = bobby.write(minute(1), &team, &to(cast.me), says("Hello"));
        me.refresh(&team);
        let query = Prepared::new(
            "query($team: String!, $name: String!, $number: String!, $stranger: String!, \
                   $root: String!) { \
               named: lines(team: $team, conversation: $name) { text } \
               numbered: lines(team: $team, conversation: $number) { text } \
               thread(team: $team, conversation: $number, root: $root) { root { text } } \
               history(team: $team, conversation: $number) { managers } \
               stranger: lines(team: $team, conversation: $stranger) { text } \
               nobody: lines(team: $team, conversation: \"@Not An Account\") { text } \
             }",
        );
        let before = world.asked();
        let request = me.open(query.request(&format!(
            r#"{{"team":"{team}","name":"{}","number":"{}","stranger":"{}","root":"{}"}}"#,
            to(cast.bobby),
            to(&numbered(cast.bobby)),
            to(DANA),
            hello.id
        )));
        let Answer { data, failed } = one(&me, &query, request);
        // NOTHING OF THE STRANGER'S WAS ASKED FOR: no file is read under a text that is no member's.
        assert_eq!(
            world
                .asked_since(before)
                .iter()
                .filter(|asked| asked.contains(DANA))
                .count(),
            0
        );
        // SOMEBODY WHO IS NO MEMBER, AND TEXT THAT IS NO ACCOUNT'S: the field fails, in the call's words.
        assert_eq!(
            failed,
            failures(&[
                ("stranger", "that is not a teammate"),
                ("nobody", "that is not a teammate")
            ])
        );
        // THE TEAMMATE'S NAME AND THE TEXT OF THEIR NUMBER ARE ONE CONVERSATION.
        assert_eq!(
            (
                each_text(&data, "named", "text"),
                each_text(&data, "numbered", "text"),
                text(member(member(&data, "thread"), "root"), "text"),
                texts(member(&data, "history"), "managers")
            ),
            (
                vec!["Hello".to_string()],
                vec!["Hello".to_string()],
                "Hello".to_string(),
                vec![cast.me.to_string(), cast.bobby.to_string()]
            )
        );
    });
}

// ------------------------------------------- what is read, and when

#[test]
fn what_a_query_needs_and_the_plugin_does_not_hold_is_read_once_and_the_first_item_is_the_answer() {
    each(|cast| {
        let (world, me, _bobby, team) = orchard(cast);
        let query = Prepared::new(
            "query($team: String!, $peer: String!) { \
               team(team: $team) { people { account } channels { id } } \
               general: lines(team: $team, conversation: \"general\") { text } \
               alone: lines(team: $team, conversation: $peer) { text } \
               unread(team: $team) { conversation count } \
             }",
        );
        let before = world.asked();
        let request = me.open(query.request(&format!(
            r#"{{"team":"{team}","peer":"{}"}}"#,
            to(cast.bobby)
        )));
        // ONE ITEM, AND IT IS THE ANSWER: never a null first and the answer after it.
        let Answer { data, failed } = one(&me, &query, request);
        let mut people = vec![cast.me.to_string(), cast.bobby.to_string()];
        people.sort_by_key(|account| number(account));
        assert_eq!(
            (
                failed,
                each_text(member(&data, "team"), "people", "account"),
                each_text(member(&data, "team"), "channels", "id"),
                each_text(&data, "general", "text"),
                each_text(&data, "alone", "text"),
                waiting(&data)
            ),
            (
                failures(&[]),
                people,
                vec!["general".to_string()],
                vec!["Welcome".to_string()],
                vec!["Hi".to_string()],
                waits(&[("general", 1), (&to(cast.bobby), 1)])
            )
        );
        // EACH OF THE TEAMMATE'S FILES WAS READ ONCE for it.
        assert_eq!(
            (
                times(&world, before, &format!("read {} t/{team}/0", cast.bobby)),
                times(
                    &world,
                    before,
                    &format!("read {} d/{team}/{}/0", cast.bobby, cast.me)
                )
            ),
            (1, 1)
        );
    });
}

#[test]
fn at_most_one_read_of_a_team_is_under_way_and_whoever_asks_meanwhile_has_its_answer() {
    each(|cast| {
        let (world, me, _bobby, team) = orchard(cast);
        let query = Prepared::new(
            "query($team: String!) { lines(team: $team, conversation: \"general\") { text } }",
        );
        let bytes = query.request(&of_team(&team));
        let before = world.asked();
        // A query's read of the team is held back at bobby's file. Meanwhile the person looks again
        // (`refresh`), and a second query is opened.
        let refresh = psio::to_pssz(&(team.clone(),));
        let (first, second, looked, meanwhile) = me.on(move |host| {
            host.park = Some(("ipfs", "app_read_of"));
            let first = host.open(APP, VIEW, bytes.clone());
            let looked = host.begin("refresh", refresh);
            let second = host.open(APP, VIEW, bytes);
            let meanwhile = (
                host.items(first).len(),
                host.items(second).len(),
                host.answered(looked),
            );
            host.release();
            (first, second, host.answered(looked), meanwhile)
        });
        // NOBODY WAS ANSWERED BEFORE THE READ ENDED,
        assert_eq!(meanwhile, (0, 0, None));
        // its answer is the one of whoever waited (something was found: the team was not held before),
        // AND BOBBY'S FILE WAS READ ONCE, not once for each of the three.
        assert_eq!(
            (
                looked,
                times(&world, before, &format!("read {} t/{team}/0", cast.bobby))
            ),
            (Some(Ok(psio::to_pssz(&true))), 1)
        );
        for request in [first, second] {
            let Answer { data, .. } = one(&me, &query, request);
            assert_eq!(each_text(&data, "lines", "text"), ["Welcome"]);
        }
    });
}

#[test]
fn a_second_look_while_one_is_under_way_waits_for_it_and_reads_nothing_itself() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Morning"));
        let before = world.asked();
        // The first look has read the members' files and is held back at a direct conversation's.
        let refresh = psio::to_pssz(&(team.clone(),));
        let (first, second, meanwhile) = me.on(move |host| {
            host.park_read = Some("d/");
            let first = host.begin("refresh", refresh.clone());
            let second = host.begin("refresh", refresh);
            let meanwhile = (host.answered(first), host.answered(second));
            host.release();
            (host.answered(first), host.answered(second), meanwhile)
        });
        assert_eq!(meanwhile, (None, None));
        let found = Some(Ok(psio::to_pssz(&true)));
        assert_eq!(
            (
                first,
                second,
                times(&world, before, &format!("read {} t/{team}/0", cast.bobby))
            ),
            (found.clone(), found, 1)
        );
    });
}

#[test]
fn a_look_that_was_let_go_of_leaves_the_one_that_waited_for_it_to_read() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Morning"));
        let refresh = psio::to_pssz(&(team.clone(),));
        let (first, second) = me.on(move |host| {
            host.park = Some(("ipfs", "app_read_of"));
            let first = host.begin("refresh", refresh.clone());
            let second = host.begin("refresh", refresh);
            // Whoever asked first lets go (their page went away): its read is under way no more.
            host.withdraw(first);
            let ended = (host.answered(first), host.answered(second));
            // (What the world answers the read that was let go of is nobody's.)
            host.release();
            ended
        });
        assert_eq!((first, second), (None, Some(Ok(psio::to_pssz(&true)))));
    });
}

#[test]
fn two_queries_that_need_one_conversation_read_it_once() {
    each(|cast| {
        let (world, me, _bobby, team) = orchard(cast);
        // (The team's files are held: its page was opened. The conversation with bobby is not.)
        me.team(&team);
        let query = Prepared::new(
            "query($team: String!, $peer: String!) { \
               lines(team: $team, conversation: $peer) { text } }",
        );
        let bytes = query.request(&format!(
            r#"{{"team":"{team}","peer":"{}"}}"#,
            to(cast.bobby)
        ));
        let before = world.asked();
        let (first, second, meanwhile) = me.on(move |host| {
            host.park_read = Some("d/");
            let first = host.open(APP, VIEW, bytes.clone());
            let second = host.open(APP, VIEW, bytes);
            let meanwhile = (host.items(first).len(), host.items(second).len());
            host.release();
            (first, second, meanwhile)
        });
        assert_eq!(meanwhile, (0, 0));
        for request in [first, second] {
            let Answer { data, .. } = one(&me, &query, request);
            assert_eq!(each_text(&data, "lines", "text"), ["Hi"]);
        }
        assert_eq!(
            times(
                &world,
                before,
                &format!("read {} d/{team}/{}/0", cast.bobby, cast.me)
            ),
            1
        );
    });
}

#[test]
fn the_persons_own_record_is_read_once_however_many_ask_for_it_at_a_start() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        drop(me);
        let before = world.asked();
        // The plugin starts, and its first read (for the badge) is held back at the person's record.
        let me = world.device_with(cast.me, |host| host.park = Some(("ipfs", "app_read")));
        let query = Prepared::new("{ teams { id } }");
        let request = me.open(query.request("{}"));
        none(&me, request);
        me.on(|host| host.release());
        let Answer { data, .. } = one(&me, &query, request);
        assert_eq!(each_text(&data, "teams", "id"), [team]);
        assert_eq!(times(&world, before, &format!("read {} own", cast.me)), 1);
    });
}

// ------------------------------------------- a read that failed

#[test]
fn a_record_the_vault_cannot_open_is_the_fields_failure_and_is_read_again_when_a_query_is_opened() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        drop(me);
        let me = world.device_with(cast.me, |host| host.locked = true);
        let query = Prepared::new("{ session { account } teams { id } }");
        let first = me.open(query.request("{}"));
        let Answer { data, failed } = one(&me, &query, first);
        // (Who is signed in is said all the same: the vault is not needed for it.)
        assert_eq!(text(member(&data, "session"), "account"), cast.me);
        assert_eq!(failed, failures(&[("teams", LOCKED)]));
        // The vault opens. A QUERY THAT IS OPENED reads again, and what it read is the first one's
        // answer too.
        me.on(|host| host.locked = false);
        let second = me.open(query.request("{}"));
        for request in [second, first] {
            let Answer { data, failed } = one(&me, &query, request);
            assert_eq!(failed, failures(&[]));
            assert_eq!(each_text(&data, "teams", "id"), [team.clone()]);
        }
    });
}

#[test]
fn what_a_teammate_wrote_to_the_person_and_cannot_be_read_is_not_counted_and_not_read_again_by_itself(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let query =
            Prepared::new("query($team: String!) { unread(team: $team) { conversation count } }");
        let request = me.open(query.request(&of_team(&team)));
        assert_eq!(waiting(&one(&me, &query, request).data), waits(&[]));
        // dana joins the team and writes to the person alone. The person's vault is locked when their
        // plugin learns of her (a look at the members' files, which the vault is not needed for).
        bobby.invite(&team, DANA);
        let dana = world.device(DANA);
        dana.join(cast.bobby);
        dana.write(minute(1), &team, &to(cast.me), says("psst"));
        me.on(|host| host.locked = true);
        let before = world.asked();
        let taken: Result<String, String> = me.try_call(
            "create_channel",
            (team.clone(), "plans".to_string(), String::new(), 0u32),
        );
        assert!(taken.is_err());
        let hers = format!("read {DANA} d/{team}/{}/0", cast.me);
        // HER FILE WAS READ FOR THE QUERY, AND DOES NOT OPEN: nothing is known of it, so nothing of it is
        // counted, and the query has nothing new to say.
        assert_eq!(
            (times(&world, before, &hers), me.items(request).len()),
            (1, 0)
        );
        // The vault opens, and something else changes (the person writes). THE READ THAT FAILED IS NOT
        // TRIED AGAIN BY ITSELF, and the query is not answered again.
        me.on(|host| host.locked = false);
        me.write(minute(2), &team, "general", says("Anyone?"));
        assert_eq!(
            (times(&world, before, &hers), me.items(request).len()),
            (1, 0)
        );
        // The page as it is opens the conversation with her (its call reads it): WHAT IS HELD IS ANOTHER,
        // and the open query says so.
        assert_eq!(me.lines(&team, &to(DANA)).len(), 1);
        assert_eq!(
            waiting(&one(&me, &query, request).data),
            waits(&[(&to(DANA), 1)])
        );
    });
}

#[test]
fn how_far_a_conversation_was_read_that_the_device_cannot_say_fails_the_field_until_the_person_acts(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let query =
            Prepared::new("query($team: String!) { unread(team: $team) { conversation count } }");
        let request = me.open(query.request(&of_team(&team)));
        assert_eq!(waiting(&one(&me, &query, request).data), waits(&[]));
        bobby.write(minute(1), &team, "general", says("Morning"));
        // The device's store fails. The person looks again: what bobby wrote is found, and how far
        // they read the channel cannot be said.
        me.on(|host| host.failing = Some((HOST, "table_get")));
        me.refresh(&team);
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(
            (failed, member(&data, "unread").is_null()),
            (
                failures(&[("unread", "it could not be read just now")]),
                true
            )
        );
        // The store answers again, and something else changes. THE FIELD FAILS AS BEFORE: the device is
        // not asked again by itself.
        me.on(|host| host.failing = None);
        let before = world.asked();
        me.write(minute(2), &team, "plans", says("A note"));
        assert_eq!(
            (
                world
                    .asked_since(before)
                    .iter()
                    .filter(|asked| asked.starts_with("get "))
                    .count(),
                me.items(request).len()
            ),
            (0, 0)
        );
        // THE PERSON ACTS (they look again): it is asked again, and answers.
        me.refresh(&team);
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(
            (failed, waiting(&data)),
            (failures(&[]), waits(&[("general", 1)]))
        );
    });
}

// ------------------------------------------- when a query is answered again

#[test]
fn what_the_person_writes_is_in_the_next_item() {
    each(|cast| {
        let Scene { me, team, .. } = garden(cast);
        let query = Prepared::new(
            "query($team: String!, $peer: String!) { \
               general: lines(team: $team, conversation: \"general\") { text } \
               alone: lines(team: $team, conversation: $peer) { text } }",
        );
        let request = me.open(query.request(&format!(
            r#"{{"team":"{team}","peer":"{}"}}"#,
            to(cast.bobby)
        )));
        let said = |answer: Answer| {
            (
                each_text(&answer.data, "general", "text"),
                each_text(&answer.data, "alone", "text"),
            )
        };
        let nothing: Vec<String> = Vec::new();
        assert_eq!(
            said(one(&me, &query, request)),
            (nothing.clone(), nothing.clone())
        );
        me.write(minute(1), &team, "general", says("To all"));
        assert_eq!(
            said(one(&me, &query, request)),
            (vec!["To all".to_string()], nothing)
        );
        me.write(minute(2), &team, &to(cast.bobby), says("To one"));
        assert_eq!(
            said(one(&me, &query, request)),
            (vec!["To all".to_string()], vec!["To one".to_string()])
        );
    });
}

#[test]
fn what_a_look_at_the_teammates_files_finds_is_in_the_next_item() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let query = Prepared::new(
            "query($team: String!) { \
               lines(team: $team, conversation: \"general\") { text } \
               unread(team: $team) { conversation count } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                each_text(&answer.data, "lines", "text"),
                waiting(&answer.data),
            )
        };
        assert_eq!(said(one(&me, &query, request)), (vec![], waits(&[])));
        bobby.write(minute(1), &team, "general", says("Morning"));
        // THE PERSON LOOKS AGAIN (`refresh`).
        me.refresh(&team);
        assert_eq!(
            said(one(&me, &query, request)),
            (vec!["Morning".to_string()], waits(&[("general", 1)]))
        );
    });
}

#[test]
fn what_a_note_heard_from_a_teammate_who_is_present_brings_is_in_the_next_item() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let query = Prepared::new(
            "query($team: String!) { \
               lines(team: $team, conversation: \"general\") { text } \
               unread(team: $team) { conversation count } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                each_text(&answer.data, "lines", "text"),
                waiting(&answer.data),
            )
        };
        assert_eq!(said(one(&me, &query, request)), (vec![], waits(&[])));
        // A TEAMMATE WHO IS PRESENT SAYS THEY WROTE (`heard`): nobody looked again.
        bobby.write(minute(1), &team, "general", says("Still there?"));
        me.heard(cast.bobby);
        assert_eq!(
            said(one(&me, &query, request)),
            (vec!["Still there?".to_string()], waits(&[("general", 1)]))
        );
    });
}

#[test]
fn what_a_calls_own_read_of_the_team_finds_is_in_the_next_item() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let query = Prepared::new(
            "query($team: String!) { lines(team: $team, conversation: \"general\") { text } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        assert_eq!(
            each_text(&one(&me, &query, request).data, "lines", "text"),
            Vec::<String>::new()
        );
        bobby.write(minute(1), &team, "general", says("Morning"));
        // The page as it is asks for a channel under a name that is taken: the call reads the members'
        // files to know that, and changes nothing itself.
        let taken: Result<String, String> = me.try_call(
            "create_channel",
            (team.clone(), "plans".to_string(), String::new(), 0u32),
        );
        assert!(taken.is_err());
        assert_eq!(
            each_text(&one(&me, &query, request).data, "lines", "text"),
            ["Morning"]
        );
    });
}

#[test]
fn a_line_saved_a_team_made_and_a_team_joined_are_in_the_next_item() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let line = me.write(minute(1), &team, "general", says("Keep this"));
        let query = Prepared::new(
            "query($team: String!) { \
               teams { name } saved(team: $team) { line { id saved } } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                each_text(&answer.data, "teams", "name"),
                list(&answer.data, "saved")
                    .iter()
                    .map(|found| {
                        let line = member(found, "line");
                        (text(line, "id"), flag(line, "saved"))
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let garden = vec!["Garden".to_string()];
        assert_eq!(said(one(&me, &query, request)), (garden.clone(), vec![]));
        let _: String = me.call("save", (team.clone(), line.id.clone(), true));
        assert_eq!(
            said(one(&me, &query, request)),
            (garden.clone(), vec![(line.id.clone(), true)])
        );
        let _: String = me.call("save", (team.clone(), line.id.clone(), false));
        assert_eq!(said(one(&me, &query, request)), (garden, vec![]));
        // A TEAM JOINED.
        let orchard = bobby.create_team("Orchard");
        bobby.invite(&orchard, cast.me);
        assert_eq!(me.join(cast.bobby), orchard);
        assert_eq!(said(one(&me, &query, request)).0, ["Garden", "Orchard"]);
        // A TEAM MADE.
        me.create_team("Meadow");
        assert_eq!(
            said(one(&me, &query, request)).0,
            ["Garden", "Orchard", "Meadow"]
        );
    });
}

#[test]
fn a_name_that_was_read_is_in_the_next_item() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        let query = Prepared::new(
            "query($team: String!) { session { name } team(team: $team) { people { name } } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                text(member(&answer.data, "session"), "name"),
                each_text(member(&answer.data, "team"), "people", "name"),
            )
        };
        let mut people = vec![
            cast.me.to_string(),
            cast.bobby.to_string(),
            cast.carol.to_string(),
        ];
        people.sort_by_key(|account| number(account));
        assert_eq!(
            said(one(&me, &query, request)),
            (cast.me.to_string(), people.clone())
        );
        world.shared(|world| {
            world.names.insert(cast.me.to_string(), "Allie".to_string());
            world
                .names
                .insert(cast.carol.to_string(), "Caz".to_string());
        });
        me.names(&team);
        let named: Vec<String> = people
            .iter()
            .map(|account| match account.as_str() {
                a if a == cast.me => "Allie".to_string(),
                a if a == cast.carol => "Caz".to_string(),
                a => a.to_string(),
            })
            .collect();
        assert_eq!(
            said(one(&me, &query, request)),
            ("Allie".to_string(), named)
        );
    });
}

#[test]
fn what_the_person_viewed_waits_no_more_in_the_next_item() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        let first = bobby.write(minute(1), &team, "general", says("One"));
        let second = bobby.write(minute(2), &team, "general", says("Two"));
        me.refresh(&team);
        let query =
            Prepared::new("query($team: String!) { unread(team: $team) { conversation count } }");
        let request = me.open(query.request(&of_team(&team)));
        assert_eq!(
            waiting(&one(&me, &query, request).data),
            waits(&[("general", 2)])
        );
        me.mark_read(&team, "general", &first.id);
        assert_eq!(
            waiting(&one(&me, &query, request).data),
            waits(&[("general", 1)])
        );
        me.mark_read(&team, "general", &second.id);
        assert_eq!(waiting(&one(&me, &query, request).data), waits(&[]));
    });
}

#[test]
fn what_another_page_of_the_persons_on_the_device_viewed_is_said_when_this_one_looks_again() {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        let line = bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        let query =
            Prepared::new("query($team: String!) { unread(team: $team) { conversation count } }");
        let request = me.open(query.request(&of_team(&team)));
        assert_eq!(
            waiting(&one(&me, &query, request).data),
            waits(&[("general", 1)])
        );
        // (The device is the one the person's first page is on: `World::device` names it by the account.)
        let other = world.device_named(cast.me, cast.me);
        other.mark_read(&team, "general", &line.id);
        // No file changed: how far the person read is asked of the device again, and that alone is news.
        me.refresh(&team);
        assert_eq!(waiting(&one(&me, &query, request).data), waits(&[]));
    });
}

#[test]
fn what_was_taken_out_of_the_persons_files_is_gone_from_the_next_item() {
    each(|cast| {
        let Scene { me, team, .. } = garden(cast);
        me.write(minute(1), &team, "plans", says("Old"));
        me.set_history(minute(2), &team, "plans", 1);
        // Two days on, what was written before the limit is past it.
        me.clock(minute(2) + 2 * DAY_MS);
        let query = Prepared::new(
            "query($team: String!) { \
               history(team: $team, conversation: \"plans\") { days pastLimit } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            let history = member(&answer.data, "history");
            (uint(history, "days"), uint(history, "pastLimit"))
        };
        assert_eq!(said(one(&me, &query, request)), (1, 1));
        let _: String = me.call("free_space", (team.clone(), "plans".to_string()));
        assert_eq!(said(one(&me, &query, request)), (1, 0));
    });
}

#[test]
fn what_passes_a_conversations_limit_leaves_the_answer_at_the_next_change_and_not_because_time_passed(
) {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Old"));
        me.refresh(&team);
        me.set_history(minute(2), &team, "general", 1);
        let query = Prepared::new(
            "query($team: String!) { lines(team: $team, conversation: \"general\") { text } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        // (What bobby wrote, and the line that says the limit was set.)
        assert_eq!(
            each_text(&one(&me, &query, request).data, "lines", "text"),
            ["Old", ""]
        );
        // Two days pass. NOTHING IS ANSWERED AGAIN BECAUSE TIME PASSED.
        me.clock(minute(2) + 2 * DAY_MS);
        none(&me, request);
        // Something changes elsewhere: the answer is made again, as of now.
        me.write(minute(3) + 2 * DAY_MS, &team, "plans", says("Elsewhere"));
        assert_eq!(
            each_text(&one(&me, &query, request).data, "lines", "text"),
            Vec::<String>::new()
        );
    });
}

// ------------------------------------------- who is answered

#[test]
fn a_query_opened_before_anybody_is_signed_in_says_so_and_is_answered_again_for_whoever_signs_in() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        drop(me);
        let query = Prepared::new("{ session { account } teams { id } }");
        let bytes = query.request("{}");
        let opened = Arc::new(Mutex::new(None));
        let me = world.device_with(cast.me, {
            let opened = opened.clone();
            move |host| {
                // (The plugin is started with nobody signed in: the broker's first word says so.)
                host.sign_in("");
                let request = host.open(APP, VIEW, bytes);
                *opened.lock().unwrap() = Some((request, host.items(request)));
            }
        });
        let (request, before) = opened.lock().unwrap().take().unwrap();
        // NOBODY IS SIGNED IN: `session` is null, and every other field fails with that.
        assert_eq!(before.len(), 1);
        let Answer { data, failed } = read(&query, &before[0]);
        assert!(member(&data, "session").is_null());
        assert_eq!(failed, failures(&[("teams", NOT_SIGNED_IN)]));
        // THE ACCOUNT THAT SIGNED IN is answered.
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(
            (
                failed,
                text(member(&data, "session"), "account"),
                each_text(&data, "teams", "id")
            ),
            (failures(&[]), cast.me.to_string(), vec![team])
        );
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn another_account_that_signs_in_is_answered_its_own_and_nothing_of_the_one_before() {
    each(|cast| {
        let Scene { me, team, .. } = garden(cast);
        let line = me.write(minute(1), &team, "general", says("Mine to keep"));
        let _: String = me.call("save", (team.clone(), line.id.clone(), true));
        let query = Prepared::new(
            "query($team: String!) { session { account } saved(team: $team) { line { id } } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: &Answer| {
            (
                text(member(&answer.data, "session"), "account"),
                list(&answer.data, "saved")
                    .iter()
                    .map(|found| text(member(found, "line"), "id"))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            said(&one(&me, &query, request)),
            (cast.me.to_string(), vec![line.id])
        );
        // bobby signs in on the device: the open query is answered again, for bobby.
        let bobby = cast.bobby;
        me.on(move |host| host.sign_in(bobby));
        let answer = one(&me, &query, request);
        assert_eq!(
            (answer.failed.clone(), said(&answer)),
            (failures(&[]), (cast.bobby.to_string(), vec![]))
        );
        // carol signs in, and her vault is locked here: who is signed in is said, and what cannot be
        // opened is the field's failure. Nothing of bobby's is answered her.
        let carol = cast.carol;
        me.on(move |host| {
            host.locked = true;
            host.sign_in(carol)
        });
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(text(member(&data, "session"), "account"), cast.carol);
        assert_eq!(failed, failures(&[("saved", LOCKED)]));
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn an_account_that_signs_in_while_a_query_reads_is_answered_its_own_and_the_query_stays_open() {
    each(|cast| {
        let (_world, me, _bobby, team) = orchard(cast);
        let query = Prepared::new(
            "query($team: String!) { \
               session { account } \
               lines(team: $team, conversation: \"general\") { text } \
             }",
        );
        let bytes = query.request(&of_team(&team));
        // The query's read of the team (nothing of it is held yet) is held back at bobby's file.
        // Meanwhile bobby, who is in the team too, signs in on the device, and the read of bobby's
        // own record is held back as well. Then both are answered, in that order.
        let bobby = cast.bobby;
        let (request, meanwhile) = me.on(move |host| {
            host.park = Some(("ipfs", "app_read_of"));
            let request = host.open(APP, VIEW, bytes);
            host.park = Some(("ipfs", "app_read"));
            host.sign_in(bobby);
            let meanwhile = host.items(request).len();
            host.release();
            (request, meanwhile)
        });
        assert_eq!(meanwhile, 0);
        // ONE ITEM, AND IT IS BOBBY'S: what was read for the person before is nothing of bobby's, what
        // could not be read for them is no failure of bobby's, and what the query lacks is read for
        // bobby, the team the person's read was under way of too. THE QUERY IS OPEN STILL.
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(
            (
                failed,
                text(member(&data, "session"), "account"),
                each_text(&data, "lines", "text"),
                me.ended(request)
            ),
            (
                failures(&[]),
                cast.bobby.to_string(),
                vec!["Welcome".to_string()],
                None
            )
        );
    });
}

// NO REAL HOST MAKES THIS STATE (another account signed in to a live instance); held all the same: `login` allows it.
#[test]
fn what_could_not_be_read_for_the_account_before_is_no_failure_of_the_one_that_signs_in() {
    each(|cast| {
        let Scene {
            world, me, team, ..
        } = garden(cast);
        drop(me);
        // The plugin starts for the person, and the read of their own record is held back. A query
        // that is opened waits for it.
        let me = world.device_with(cast.me, |host| host.park = Some(("ipfs", "app_read")));
        let query = Prepared::new("{ session { account } teams { id } }");
        let bytes = query.request("{}");
        let bobby = cast.bobby;
        let (request, meanwhile) = me.on(move |host| {
            let request = host.open(APP, VIEW, bytes);
            // bobby signs in, and the read of bobby's own record is held back too.
            host.park = Some(("ipfs", "app_read"));
            host.sign_in(bobby);
            let meanwhile = host.items(request).len();
            // The person's record could not be read. Then bobby's is.
            host.fail_first();
            host.release();
            (request, meanwhile)
        });
        assert_eq!(meanwhile, 0);
        // ONE ITEM, AND IT IS BOBBY'S, WHOLE: the read that failed was the person's, and it is not
        // the failure of bobby's field.
        let Answer { data, failed } = one(&me, &query, request);
        assert_eq!(
            (
                failed,
                text(member(&data, "session"), "account"),
                each_text(&data, "teams", "id")
            ),
            (failures(&[]), cast.bobby.to_string(), vec![team])
        );
    });
}

#[test]
fn a_live_query_is_answered_to_teams_own_view_and_to_nobody_else() {
    each(|cast| {
        let Scene { me, .. } = garden(cast);
        let query = Prepared::new("{ session { account } }");
        // NOT THE LANDING PAGE, not another app's plugin, not another app's view; and not another
        // app's plugin where Teams' own page began the chain of requests either: a view opens one.
        for (origin, from) in [
            ("www", "www"),
            ("shop", "shop"),
            ("shop", "shop/view"),
            (APP, "shop"),
        ] {
            let bytes = query.request("{}");
            let refused = me.on(move |host| {
                let request = host.open(origin, from, bytes);
                (host.items(request).len(), host.ended.get(&request).cloned())
            });
            assert_eq!(
                refused,
                (0, Some("this is for the app's own page".to_string()))
            );
        }
    });
}

#[test]
fn a_teammate_whose_conversation_cannot_be_asked_about_is_named_in_the_next_item_until_it_can_be() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        bobby.write(minute(1), &team, &to(cast.me), says("Hello"));
        let query = Prepared::new(&format!(
            "query($team: String!) {{ team(team: $team) {{ unreadFrom }} \
               alone: lines(team: $team, conversation: \"{}\") {{ text }} }}",
            to(cast.bobby)
        ));
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                texts(member(&answer.data, "team"), "unreadFrom"),
                each_text(&answer.data, "alone", "text"),
            )
        };
        let hello = vec!["Hello".to_string()];
        assert_eq!(said(one(&me, &query, request)), (vec![], hello.clone()));
        // NOTHING UNDER d/ CAN BE ASKED ABOUT JUST NOW (the test's pen says so), and the person looks
        // again: what is held of the conversation is still said, AND ITS TEAMMATE IS NAMED.
        me.on(|host| host.fail_under = Some("d/"));
        me.refresh(&team);
        assert_eq!(
            said(one(&me, &query, request)),
            (vec![cast.bobby.to_string()], hello.clone())
        );
        // (Looked at again while it cannot be asked about: nothing is another.)
        me.refresh(&team);
        none(&me, request);
        // FILES ANSWERS AGAIN: nobody is named.
        me.on(|host| host.fail_under = None);
        me.refresh(&team);
        assert_eq!(said(one(&me, &query, request)), (vec![], hello));
    });
}

#[test]
fn a_member_shown_from_what_the_device_kept_is_named_in_the_first_item_and_no_more_once_files_answers(
) {
    each(|cast| {
        let Scene {
            world,
            me,
            bobby,
            team,
            ..
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Morning"));
        me.refresh(&team);
        // THE PLUGIN IS STARTED AGAIN WHILE FILES TAKES BOBBY'S NAME FOR NO ACCOUNT'S (the test's pen
        // says so): what the device kept of him is said, AND HE IS NAMED.
        world.shared(|world| world.refused.insert(cast.bobby.to_string()));
        drop(me);
        let me = world.device(cast.me);
        let query = Prepared::new(
            "query($team: String!) { team(team: $team) { unreadFrom } \
               lines(team: $team, conversation: \"general\") { text } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                texts(member(&answer.data, "team"), "unreadFrom"),
                each_text(&answer.data, "lines", "text"),
            )
        };
        let morning = vec!["Morning".to_string()];
        assert_eq!(
            said(one(&me, &query, request)),
            (vec![cast.bobby.to_string()], morning.clone())
        );
        // FILES ANSWERS AGAIN, and nothing of his changed: the next item names nobody.
        world.shared(|world| world.refused.remove(cast.bobby));
        me.refresh(&team);
        assert_eq!(said(one(&me, &query, request)), (vec![], morning));
    });
}

#[test]
fn members_whose_files_cannot_be_asked_about_are_named_in_the_next_item_until_they_can_be() {
    each(|cast| {
        let Scene {
            me, bobby, team, ..
        } = garden(cast);
        bobby.write(minute(1), &team, "general", says("Morning"));
        // (The person looked: every file of the team and every conversation is held.)
        me.refresh(&team);
        let query = Prepared::new(
            "query($team: String!) { team(team: $team) { unreadFrom } \
               lines(team: $team, conversation: \"general\") { text } }",
        );
        let request = me.open(query.request(&of_team(&team)));
        let said = |answer: Answer| {
            (
                texts(member(&answer.data, "team"), "unreadFrom"),
                each_text(&answer.data, "lines", "text"),
            )
        };
        let morning = vec!["Morning".to_string()];
        assert_eq!(said(one(&me, &query, request)), (vec![], morning.clone()));
        // NO FILE OF THE TEAM CAN BE ASKED ABOUT JUST NOW (the test's pen says so; every conversation
        // can), and the person looks again: what is held is still said, AND EVERY MEMBER IS NAMED, in
        // the order of their accounts' numbers. Nothing else changed: this item says only who is named.
        me.on(|host| host.fail_under = Some("t/"));
        assert!(!me.refresh(&team));
        let mut all = [cast.me, cast.bobby, cast.carol];
        all.sort_by_key(|account| number(account));
        assert_eq!(
            said(one(&me, &query, request)),
            (all.map(str::to_string).to_vec(), morning.clone())
        );
        // (Looked at again while they cannot be asked about: nothing is another.)
        assert!(!me.refresh(&team));
        none(&me, request);
        // FILES ANSWERS AGAIN, and nothing of theirs changed: the next item names nobody.
        me.on(|host| host.fail_under = None);
        assert!(!me.refresh(&team));
        assert_eq!(said(one(&me, &query, request)), (vec![], morning));
    });
}
