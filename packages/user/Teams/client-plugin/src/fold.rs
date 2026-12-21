//! WHAT IS STORED, AND WHAT IS SHOWN OF IT. No host, no clock, no key:
//! the formats of a member's file (pssz), and the one definition of how
//! the members' files of a team become the lines of a conversation.
//!
//! A FILE IS ITS OWNER'S WORD AND NOBODY ELSE'S. The file store only lets an
//! account write its own files, so everything in `alice`'s file was written
//! by `alice`: an entry has no author field, and an edit or a reaction in
//! one member's file can never pass as another member's.
//!
//! Everything only grows (a channel, a member, an entry), so two members
//! who read the same files show the same thing whatever order they read
//! them in: a set of channels, a set of members, and lines ordered by
//! (time said, id).

use psibase_client_plugin::names::AccountNumber;
use psio::{PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::{BTreeMap, BTreeSet};
use teams_client_api::{Channel, Found, Line, Picture, Reaction, Thread, MAX_LINES, MAX_MEMBERS};

pub const TEXT: u8 = 0;
pub const EDIT: u8 = 1;
pub const REACT: u8 = 2;
/// How long the conversation's messages are kept, from now on (`text`: the
/// days as a number; empty: forever). See [`cutoff`].
pub const KEEP: u8 = 3;
/// `Stored::v` / `StoredDirect::v` of a part that is CLOSED whatever its
/// size: one that was full and was stored again without what was past the
/// limit. (Any other part says 1 and is closed once it is full.)
pub const CLOSED: u32 = 2;
pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct StoredChannel {
    pub id: String,
    pub name: String,
    pub about: String,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct StoredPicture {
    pub name: String,
    pub mime: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
}

/// One thing a member said: a message ([`TEXT`]), new words for a message
/// of their own ([`EDIT`]: `target`, `text`), a reaction put or taken
/// back ([`REACT`]: `target`, `emoji`, `on`), or how long the conversation
/// keeps its messages from now on ([`KEEP`]: `text`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Entry {
    pub id: String,
    pub conv: String,
    pub at_ms: u64,
    pub kind: u8,
    pub text: String,
    pub mentions: Vec<String>,
    pub pictures: Vec<StoredPicture>,
    pub parent: String,
    pub also: bool,
    pub target: String,
    pub emoji: String,
    pub on: bool,
}

/// A part of a member's file of a team: the channels they made, the
/// accounts they invited, and what they said in the channels.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Stored {
    pub v: u32,
    pub channels: Vec<StoredChannel>,
    pub members: Vec<String>,
    pub entries: Vec<Entry>,
}

/// A member's file as one, from its parts in their order (`parts`).
pub fn whole<'a>(parts: impl Iterator<Item = &'a Stored>) -> Stored {
    let mut all = Stored {
        v: 1,
        ..Stored::default()
    };
    for part in parts {
        all.channels.extend(part.channels.iter().cloned());
        all.members.extend(part.members.iter().cloned());
        all.entries.extend(part.entries.iter().cloned());
    }
    all
}

/// What a member said to ONE teammate: sealed for the two of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct StoredDirect {
    pub v: u32,
    pub entries: Vec<Entry>,
}

/// The files of a conversation, each with the account whose file it is.
pub type Files<'a> = [(&'a str, &'a [Entry])];

/// The members of a team: its files' owners' invitations, from `known` on.
///
/// A MEMBER IS AN ACCOUNT, and an account is its NUMBER
/// (gofractally/psibase#2718): named by two texts (its name, and the text
/// of its number where the name is hashed) it is ONE member, and the
/// members are in the order of their numbers. It is shown by its name
/// where anything names it so (a member's files are kept under the name),
/// else by the text it was named by. A text that names no account is no
/// member.
pub fn members(known: &[String], files: &[(&str, &Stored)]) -> Vec<String> {
    let mut all: BTreeMap<u64, &String> = BTreeMap::new();
    let named = files.iter().flat_map(|(_, file)| &file.members);
    for text in known.iter().chain(named) {
        let Some(account) = number(text) else {
            continue;
        };
        let shown = all.entry(account).or_insert(text);
        if shown.starts_with('#') && !text.starts_with('#') {
            *shown = text;
        }
    }
    all.into_values().take(MAX_MEMBERS).cloned().collect()
}

/// A team's channels: every channel any member made, the earliest of one id.
pub fn channels(files: &[(&str, &Stored)]) -> Vec<Channel> {
    let mut by_id: BTreeMap<&str, &StoredChannel> = BTreeMap::new();
    for (_, file) in files {
        for channel in &file.channels {
            let held = by_id.entry(&channel.id).or_insert(channel);
            if channel.at_ms < held.at_ms {
                *held = channel;
            }
        }
    }
    let mut all: Vec<&StoredChannel> = by_id.into_values().collect();
    all.sort_by(|a, b| (a.at_ms, &a.id).cmp(&(b.at_ms, &b.id)));
    all.into_iter()
        .map(|c| Channel {
            id: c.id.clone(),
            name: c.name.clone(),
            about: c.about.clone(),
        })
        .collect()
}

/// Who made each channel: the owner of the file its earliest record is in.
pub fn makers(files: &[(&str, &Stored)]) -> BTreeMap<String, String> {
    let mut by_id: BTreeMap<&str, (u64, &str)> = BTreeMap::new();
    for (owner, file) in files {
        for channel in &file.channels {
            let held = by_id.entry(&channel.id).or_insert((channel.at_ms, owner));
            if (channel.at_ms, *owner) < *held {
                *held = (channel.at_ms, owner);
            }
        }
    }
    by_id
        .into_iter()
        .map(|(id, (_, owner))| (id.to_string(), owner.to_string()))
        .collect()
}

// ---- how long a conversation keeps its messages ----
//
// A conversation keeps its messages forever until somebody who may say so
// (`may`) says a number of days. From then on every reader leaves out what
// is older than that, whoever wrote it and whether or not its writer's app
// has taken it out of their files yet; and each member's app takes its own
// out when it next stores (`past`).
//
// WHAT IS GONE STAYS GONE. A limit that is made longer does not bring back
// what a shorter one removed: the line below which nothing is shown
// ([`cutoff`]) is the latest any limit ever drew, not only today's.
//
// THE RULE FOR THREADS: a thread goes with its first message. Once that is
// past the limit its answers are left out too, the newer ones as well, and
// those that were also sent to the conversation. (An answer is newer than
// what it answers, so no answer goes before its thread does.)

/// The days a [`KEEP`] entry says (0: forever). None: it says nothing readable.
pub fn keep_days(entry: &Entry) -> Option<u32> {
    match entry.text.as_str() {
        "" => Some(0),
        days => days.parse().ok(),
    }
}

/// A change of how long a conversation keeps its messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: String,
    pub at_ms: u64,
    pub by: String,
    pub days: u32,
}

/// The changes of `conv`'s limit by those who `may` make them, in order.
pub fn kept(files: &Files, conv: &str, may: &dyn Fn(&str) -> bool) -> Vec<Kept> {
    let mut all: Vec<Kept> = Vec::new();
    for (author, entries) in files.iter().filter(|(author, _)| may(author)) {
        for e in entries.iter().filter(|e| e.kind == KEEP && e.conv == conv) {
            if let Some(days) = keep_days(e) {
                all.push(Kept {
                    id: e.id.clone(),
                    at_ms: e.at_ms,
                    by: author.to_string(),
                    days,
                });
            }
        }
    }
    all.sort_by(|a, b| (a.at_ms, &a.id).cmp(&(b.at_ms, &b.id)));
    all
}

/// The days the conversation keeps its messages now (0: forever).
pub fn days_now(changes: &[Kept]) -> u32 {
    changes.last().map_or(0, |last| last.days)
}

/// The time below which nothing of the conversation is shown or kept, at
/// `now`: the latest line any limit drew while it stood (0: nothing is past any).
pub fn cutoff(changes: &[Kept], now: u64) -> u64 {
    let mut line = 0;
    for (i, change) in changes.iter().enumerate() {
        // (A change dated after now has not happened yet for this reader.)
        if change.days == 0 || change.at_ms > now {
            continue;
        }
        let stood_until = changes.get(i + 1).map_or(now, |next| next.at_ms.min(now));
        line = line.max(stood_until.saturating_sub(change.days as u64 * DAY_MS));
    }
    line
}

/// Whether an entry of a conversation whose line is `cutoff` is past it: to
/// be left out of its writer's files. (A change of the limit is never past
/// it: it is how the limit is known.)
pub fn past(entry: &Entry, cutoff: u64) -> bool {
    entry.kind != KEEP && entry.at_ms < cutoff
}

/// What a part of a member's file holds, without what is past its
/// conversation's line (`line_of`: that line, 0 where there is none):
/// what stays, in its order, and what goes. Nothing goes: the part need
/// not be stored again.
pub fn sweep(entries: &[Entry], line_of: &dyn Fn(&str) -> u64) -> (Vec<Entry>, Vec<Entry>) {
    entries
        .iter()
        .cloned()
        .partition(|e| !past(e, line_of(&e.conv)))
}

/// Every message of `conv` as it is drawn, oldest first, answers in threads
/// included (a caller takes what it shows: [`shown`], [`thread`]).
/// Nothing older than `cutoff` is in it, and no answer to a message that is
/// (see [`cutoff`]). `changes`: the changes of the limit, each drawn as a line.
pub fn fold(
    files: &Files,
    conv: &str,
    saved: &BTreeSet<String>,
    changes: &[Kept],
    cutoff: u64,
) -> Vec<Line> {
    // The first messages of threads that are past the limit: their answers go with them.
    let gone: BTreeSet<&str> = files
        .iter()
        .flat_map(|(_, entries)| entries.iter())
        .filter(|e| e.kind == TEXT && e.conv == conv && e.at_ms < cutoff)
        .map(|e| e.id.as_str())
        .collect();
    // The messages. Of two with one id the earlier stands (an id is 16
    // random bytes: a second one is somebody's copy).
    let mut lines: BTreeMap<&str, Line> = BTreeMap::new();
    for (author, entries) in files {
        for e in entries.iter().filter(|e| {
            e.kind == TEXT
                && e.conv == conv
                && e.at_ms >= cutoff
                && !gone.contains(e.parent.as_str())
        }) {
            let line = Line {
                id: e.id.clone(),
                author: author.to_string(),
                at_ms: e.at_ms,
                text: e.text.clone(),
                mentions: e.mentions.clone(),
                pictures: e
                    .pictures
                    .iter()
                    .map(|p| Picture {
                        name: p.name.clone(),
                        mime: p.mime.clone(),
                        author: author.to_string(),
                        file: p.file.clone(),
                        width: p.width,
                        height: p.height,
                    })
                    .collect(),
                parent: e.parent.clone(),
                also: e.also,
                saved: saved.contains(&e.id),
                ..Line::default()
            };
            match lines.get(e.id.as_str()) {
                Some(held) if (held.at_ms, &held.author) <= (line.at_ms, &line.author) => {}
                _ => {
                    lines.insert(&e.id, line);
                }
            }
        }
    }
    // New words: only from the file of the message's own author; the latest holds.
    let mut edited: BTreeMap<&str, u64> = BTreeMap::new();
    // Reactions: for each (message, emoji, account) what that account said last.
    let mut reacted: BTreeMap<(&str, &str, &str), (u64, bool)> = BTreeMap::new();
    for (author, entries) in files {
        for e in entries.iter().filter(|e| e.conv == conv) {
            match e.kind {
                EDIT => {
                    let Some(line) = lines.get_mut(e.target.as_str()) else {
                        continue;
                    };
                    if line.author != *author
                        || edited
                            .get(e.target.as_str())
                            .is_some_and(|at| *at >= e.at_ms)
                    {
                        continue;
                    }
                    edited.insert(&e.target, e.at_ms);
                    line.text = e.text.clone();
                    line.mentions = e.mentions.clone();
                    line.edited = true;
                }
                REACT => {
                    let key = (e.target.as_str(), e.emoji.as_str(), *author);
                    if reacted.get(&key).is_none_or(|(at, _)| *at < e.at_ms) {
                        reacted.insert(key, (e.at_ms, e.on));
                    }
                }
                _ => {}
            }
        }
    }
    for ((target, emoji, account), (_, on)) in reacted {
        let Some(line) = lines.get_mut(target) else {
            continue;
        };
        if !on {
            continue;
        }
        match line.reactions.iter_mut().find(|r| r.emoji == emoji) {
            Some(r) => r.by.push(account.to_string()),
            None => line.reactions.push(Reaction {
                emoji: emoji.to_string(),
                by: vec![account.to_string()],
            }),
        }
    }
    let mut all: Vec<Line> = lines.into_values().collect();
    all.extend(
        changes
            .iter()
            .filter(|change| change.at_ms >= cutoff)
            .map(|change| Line {
                id: change.id.clone(),
                author: change.by.clone(),
                at_ms: change.at_ms,
                history_days: Some(change.days),
                ..Line::default()
            }),
    );
    all.sort_by(|a, b| (a.at_ms, &a.id).cmp(&(b.at_ms, &b.id)));
    // What each thread holds, said on its first message.
    let answers: Vec<(String, u64, String)> = all
        .iter()
        .filter(|l| !l.parent.is_empty())
        .map(|l| (l.parent.clone(), l.at_ms, l.author.clone()))
        .collect();
    for line in all.iter_mut() {
        for (_, at, author) in answers.iter().filter(|(parent, _, _)| *parent == line.id) {
            line.thread_count += 1;
            line.thread_last_ms = *at;
            if !line.thread_people.contains(author) {
                line.thread_people.push(author.clone());
            }
        }
    }
    all
}

/// What the conversation itself shows of [`fold`]'s answer: every message
/// that is no answer in a thread, and the answers also sent to it. The newest.
pub fn shown(all: Vec<Line>) -> Vec<Line> {
    let mut lines: Vec<Line> = all
        .into_iter()
        .filter(|l| l.parent.is_empty() || l.also)
        .collect();
    if lines.len() > MAX_LINES {
        lines.drain(..lines.len() - MAX_LINES);
    }
    lines
}

pub fn thread(all: &[Line], root: &str) -> Option<Thread> {
    Some(Thread {
        root: all.iter().find(|l| l.id == root)?.clone(),
        replies: all.iter().filter(|l| l.parent == root).cloned().collect(),
    })
}

// ---- what the person has not viewed ----
//
// HOW FAR A CONVERSATION WAS READ is kept FOR EACH AUTHOR: the latest time
// of a message of theirs that the person viewed ([`Marks`]). A message's
// time is its author's word and nobody else's, so it is held against that
// author's own earlier word and nobody else's: a teammate whose clock is
// behind is not read before they wrote, and one who stamps a message with a
// year that has not come puts only their own later messages out of sight.

/// How far a conversation was read: an author's account NUMBER -> the
/// latest time (`at_ms`) of a message of theirs that the person viewed.
pub type Marks = BTreeMap<u64, u64>;

/// An account's number, from the name its file is kept under.
pub fn number(account: &str) -> Option<u64> {
    AccountNumber::from_text(account).map(|number| number.value)
}

/// Whether a line of [`fold`]'s answer is a MESSAGE THE CONVERSATION ITSELF
/// SHOWS: no change of the limit, and no answer that is only in its thread.
pub fn is_message(line: &Line) -> bool {
    line.history_days.is_none() && (line.parent.is_empty() || line.also)
}

/// Whether a line names the account `me` (its number) among those it mentions.
pub fn mentions(line: &Line, me: u64) -> bool {
    line.mentions.iter().any(|m| number(m) == Some(me))
}

/// THE MESSAGES OF A CONVERSATION THE PERSON HAS NOT VIEWED, oldest first:
/// those of [`fold`]'s answer that another account wrote later than what
/// was read of that author. `me`: the person's account number.
pub fn unread<'a>(all: &'a [Line], me: u64, marks: &Marks) -> Vec<&'a Line> {
    all.iter()
        .filter(|line| is_message(line))
        .filter(|line| {
            number(&line.author).is_some_and(|author| {
                author != me && marks.get(&author).is_none_or(|read| line.at_ms > *read)
            })
        })
        .collect()
}

/// WHAT VIEWING THE CONVERSATION AS FAR AS `line` (a line's id) READS:
/// `marks`, and for each other author the latest time of a message of
/// theirs that stands at or before that line in [`fold`]'s answer. Nothing
/// that was read is unread again. None: no such line is there.
pub fn viewed(all: &[Line], line: &str, me: u64, marks: &Marks) -> Option<Marks> {
    let at = all.iter().position(|l| l.id == line)?;
    let mut now = marks.clone();
    for seen in all[..=at].iter().filter(|l| is_message(l)) {
        if let Some(author) = number(&seen.author).filter(|author| *author != me) {
            let read = now.entry(author).or_default();
            *read = (*read).max(seen.at_ms);
        }
    }
    Some(now)
}

/// Two readings of one conversation as one: for each author the later.
pub fn both(a: &Marks, b: &Marks) -> Marks {
    let mut all = a.clone();
    for (author, at) in b {
        let read = all.entry(*author).or_default();
        *read = (*read).max(*at);
    }
    all
}

/// The threads of a conversation that the account `me` (its NUMBER) wrote
/// in or is mentioned in. Whose a line is, and whom it mentions, is
/// compared by the account's number and never by text: a mention is its
/// writer's word, and an account whose name is a hashed one has two texts
/// (its name, and that of its number alone).
pub fn threads_of(conversation: &str, all: &[Line], me: u64) -> Vec<Found> {
    let by_me = |line: &Line| number(&line.author) == Some(me);
    all.iter()
        .filter(|l| l.thread_count > 0)
        .filter_map(|root| {
            let replies: Vec<&Line> = all.iter().filter(|l| l.parent == root.id).collect();
            let mine = by_me(root) || mentions(root, me) || replies.iter().any(|r| by_me(r));
            mine.then(|| Found {
                conversation: conversation.to_string(),
                line: root.clone(),
                last: replies.last().map(|l| (*l).clone()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(id: &str, at: u64, words: &str) -> Entry {
        Entry {
            id: id.into(),
            conv: "dev".into(),
            at_ms: at,
            kind: TEXT,
            text: words.into(),
            ..Entry::default()
        }
    }
    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    #[test]
    fn lines_are_in_the_order_they_were_said_whoever_is_read_first() {
        let a = [text("a1", 10, "first"), text("a2", 30, "third")];
        let b = [text("b1", 20, "second")];
        let one = fold(&[("alice", &a), ("bob", &b)], "dev", &none(), &[], 0);
        let other = fold(&[("bob", &b), ("alice", &a)], "dev", &none(), &[], 0);
        assert_eq!(one, other);
        assert_eq!(
            one.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["first", "second", "third"]
        );
        assert_eq!(one[1].author, "bob");
    }

    #[test]
    fn only_the_author_s_own_file_changes_a_message_s_words() {
        let a = [text("a1", 10, "as written")];
        let forged = Entry {
            id: "x".into(),
            conv: "dev".into(),
            at_ms: 20,
            kind: EDIT,
            target: "a1".into(),
            text: "not what alice said".into(),
            ..Entry::default()
        };
        let lines = fold(
            &[("alice", &a), ("mallory", &[forged.clone()])],
            "dev",
            &none(),
            &[],
            0,
        );
        assert_eq!(
            (lines[0].text.as_str(), lines[0].edited),
            ("as written", false)
        );
        // The same entry in alice's own file is her edit.
        let own = [a[0].clone(), forged];
        let lines = fold(&[("alice", &own)], "dev", &none(), &[], 0);
        assert_eq!(
            (lines[0].text.as_str(), lines[0].edited),
            ("not what alice said", true)
        );
    }

    #[test]
    fn a_reaction_is_what_its_account_said_last() {
        let a = [text("a1", 10, "ship it")];
        let react = |at, on| Entry {
            id: format!("r{at}"),
            conv: "dev".into(),
            at_ms: at,
            kind: REACT,
            target: "a1".into(),
            emoji: "👍".into(),
            on,
            ..Entry::default()
        };
        let bob = [react(20, true), react(40, false), react(30, true)];
        let carol = [react(25, true)];
        let lines = fold(
            &[("alice", &a), ("bob", &bob), ("carol", &carol)],
            "dev",
            &none(),
            &[],
            0,
        );
        assert_eq!(
            lines[0].reactions,
            vec![Reaction {
                emoji: "👍".into(),
                by: vec!["carol".into()]
            }]
        );
    }

    #[test]
    fn an_answer_is_in_its_thread_and_in_the_channel_only_if_also_sent_there() {
        let a = [text("a1", 10, "question")];
        let b = [
            Entry {
                parent: "a1".into(),
                ..text("b1", 20, "quiet answer")
            },
            Entry {
                parent: "a1".into(),
                also: true,
                ..text("b2", 30, "loud answer")
            },
        ];
        let all = fold(&[("alice", &a), ("bob", &b)], "dev", &none(), &[], 0);
        let channel: Vec<String> = shown(all.clone()).into_iter().map(|l| l.text).collect();
        assert_eq!(channel, ["question", "loud answer"]);
        let t = thread(&all, "a1").unwrap();
        assert_eq!(
            (t.root.thread_count, t.root.thread_last_ms, t.replies.len()),
            (2, 30, 2)
        );
        let of = |name: &str| number(name).unwrap();
        assert_eq!(threads_of("dev", &all, of("bob")).len(), 1);
        assert_eq!(threads_of("dev", &all, of("carol")).len(), 0);
    }

    #[test]
    fn another_conversation_s_entries_are_not_in_this_one() {
        let a = [
            text("a1", 10, "here"),
            Entry {
                conv: "random".into(),
                ..text("a2", 20, "elsewhere")
            },
        ];
        assert_eq!(fold(&[("alice", &a)], "dev", &none(), &[], 0).len(), 1);
    }

    const D: u64 = DAY_MS;
    fn keep(id: &str, at: u64, days: &str) -> Entry {
        Entry {
            id: id.into(),
            conv: "dev".into(),
            at_ms: at,
            kind: KEEP,
            text: days.into(),
            ..Entry::default()
        }
    }
    fn anybody(_: &str) -> bool {
        true
    }
    /// What `dev` shows at `now`, as the words of its lines.
    fn seen(files: &Files, may: &dyn Fn(&str) -> bool, now: u64) -> Vec<String> {
        let changes = kept(files, "dev", may);
        fold(files, "dev", &none(), &changes, cutoff(&changes, now))
            .into_iter()
            .filter(|l| l.history_days.is_none())
            .map(|l| l.text)
            .collect()
    }

    #[test]
    fn what_is_older_than_the_limit_is_left_out_whoever_wrote_it() {
        // alice set 7 days on day 100; it is day 110: what was said before day 103 is gone, bob's too.
        let a = [
            text("a1", 101 * D, "alice, old"),
            keep("k1", 100 * D, "7"),
            text("a2", 105 * D, "alice, new"),
        ];
        let b = [
            text("b1", 102 * D, "bob, old"),
            text("b2", 104 * D, "bob, new"),
        ];
        let files: [(&str, &[Entry]); 2] = [("alice", &a), ("bob", &b)];
        assert_eq!(seen(&files, &anybody, 110 * D), ["bob, new", "alice, new"]);
        // A day earlier bob's old line was still inside the limit, and at the limit exactly a line stays.
        assert_eq!(
            seen(&files, &anybody, 109 * D),
            ["bob, old", "bob, new", "alice, new"]
        );
        // With no limit said, everything is kept.
        assert_eq!(
            seen(&[("alice", &a[..1]), ("bob", &b)], &anybody, 110 * D).len(),
            3
        );
    }

    #[test]
    fn only_those_who_may_change_the_limit_change_it() {
        let a = [text("a1", 101 * D, "old"), text("a2", 109 * D, "new")];
        let m = [keep("k1", 100 * D, "1")];
        let files: [(&str, &[Entry]); 2] = [("alice", &a), ("mallory", &m)];
        assert_eq!(seen(&files, &|who| who == "alice", 110 * D), ["old", "new"]);
        assert_eq!(seen(&files, &|who| who == "mallory", 110 * D), ["new"]);
    }

    #[test]
    fn the_last_change_holds_and_a_longer_limit_brings_nothing_back() {
        let lines = [
            text("a1", 80 * D, "eighty"),
            text("a2", 95 * D, "ninety-five"),
            text("a3", 99 * D, "ninety-nine"),
        ];
        // 7 days from day 100 until day 102, then 30 days. On day 102 the line stood at day 95.
        let mut a = lines.to_vec();
        a.extend([keep("k1", 100 * D, "7"), keep("k2", 102 * D, "30")]);
        let changes = kept(&[("alice", &a)], "dev", &anybody);
        assert_eq!(days_now(&changes), 30);
        assert_eq!(cutoff(&changes, 103 * D), 95 * D);
        assert_eq!(
            seen(&[("alice", &a)], &anybody, 103 * D),
            ["ninety-five", "ninety-nine"]
        );
        // Later the 30 days draw the line themselves.
        assert_eq!(cutoff(&changes, 130 * D), 100 * D);
        // Made forever again: what the 7 days removed is still gone, and nothing more goes.
        a.push(keep("k3", 104 * D, ""));
        let changes = kept(&[("alice", &a)], "dev", &anybody);
        assert_eq!((days_now(&changes), cutoff(&changes, 500 * D)), (0, 95 * D));
        // A change dated after the reader's now has not happened yet.
        assert_eq!(
            cutoff(
                &[Kept {
                    id: "k".into(),
                    at_ms: 200 * D,
                    by: "alice".into(),
                    days: 1
                }],
                150 * D
            ),
            0
        );
    }

    #[test]
    fn a_thread_goes_with_its_first_message() {
        let a = [
            text("root-old", 100 * D, "old question"),
            text("root-new", 108 * D, "new question"),
            keep("k1", 109 * D, "7"),
        ];
        let b = [
            Entry {
                parent: "root-old".into(),
                also: true,
                ..text("b1", 109 * D, "new answer to the old question")
            },
            Entry {
                parent: "root-new".into(),
                ..text("b2", 108 * D + 1, "answer that will be old first")
            },
            Entry {
                parent: "root-new".into(),
                ..text("b3", 112 * D, "later answer")
            },
        ];
        let files: [(&str, &[Entry]); 2] = [("alice", &a), ("bob", &b)];
        assert_eq!(
            seen(&files, &anybody, 110 * D),
            [
                "new question",
                "answer that will be old first",
                "later answer"
            ]
        );
        // Day 115 and a bit: the line is past the root: the thread is gone whole.
        assert_eq!(seen(&files, &anybody, 115 * D + 2), Vec::<String>::new());
    }

    #[test]
    fn a_change_of_the_limit_is_a_line_and_is_never_past_it() {
        let a = [keep("k1", 100 * D, "30"), text("a1", 101 * D, "hello")];
        let changes = kept(&[("alice", &a)], "dev", &anybody);
        let all = fold(&[("alice", &a)], "dev", &none(), &changes, 0);
        assert_eq!(
            (
                all[0].history_days,
                all[0].author.as_str(),
                all[1].history_days
            ),
            (Some(30), "alice", None)
        );
        assert!(!past(&a[0], 1000 * D) && past(&a[1], 102 * D) && !past(&a[1], 101 * D));
        // Something unreadable where the days are is no change at all.
        assert!(kept(&[("alice", &[keep("k", 1, "soon")])], "dev", &anybody).is_empty());
    }

    #[test]
    fn a_member_s_parts_lose_what_is_past_each_channel_s_own_line_and_only_those_parts_are_stored_again(
    ) {
        // alice's file in three parts. dev keeps 7 days (said in part 0), random keeps forever.
        let elsewhere = |id: &str, at| Entry {
            conv: "random".into(),
            ..text(id, at, "in random")
        };
        let parts = [
            vec![
                keep("k1", 100 * D, "7"),
                text("a1", 100 * D, "day 100"),
                elsewhere("r1", 100 * D),
            ],
            vec![
                text("a2", 104 * D, "day 104"),
                Entry {
                    id: "e1".into(),
                    conv: "dev".into(),
                    at_ms: 104 * D + 1,
                    kind: EDIT,
                    target: "a2".into(),
                    text: "day 104, edited".into(),
                    ..Entry::default()
                },
            ],
            vec![text("a3", 110 * D, "day 110"), elsewhere("r2", 110 * D)],
        ];
        let at = |now: u64| {
            let all: Vec<Entry> = parts.concat();
            let changes = kept(&[("alice", &all)], "dev", &anybody);
            let line = cutoff(&changes, now);
            parts
                .iter()
                .map(|part| sweep(part, &|conv| if conv == "dev" { line } else { 0 }))
                .map(|(stay, gone)| {
                    (
                        stay.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
                        gone.len(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        // Day 106: nothing is 7 days old yet. No part has anything to lose.
        assert!(at(106 * D).iter().all(|(_, gone)| *gone == 0));
        // Day 108: day 100's message is past the line. The change of the limit and random's line stay in part 0.
        assert_eq!(
            at(108 * D),
            [
                (ids(&["k1", "r1"]), 1),
                (ids(&["a2", "e1"]), 0),
                (ids(&["a3", "r2"]), 0)
            ]
        );
        // Day 112: day 104's message and its edit too. Part 2 is never touched.
        assert_eq!(
            at(112 * D),
            [
                (ids(&["k1", "r1"]), 1),
                (ids(&[]), 2),
                (ids(&["a3", "r2"]), 0)
            ]
        );
    }

    #[test]
    fn a_channel_s_maker_is_whose_file_has_its_earliest_record() {
        let file = |at| Stored {
            channels: vec![StoredChannel {
                id: "design".into(),
                name: "design".into(),
                about: String::new(),
                at_ms: at,
            }],
            ..Stored::default()
        };
        let (a, b) = (file(20), file(10));
        assert_eq!(
            makers(&[("alice", &a), ("bob", &b)])
                .get("design")
                .map(String::as_str),
            Some("bob")
        );
    }

    #[test]
    fn a_channel_made_twice_is_one_channel_the_earlier() {
        let file = |at, about: &str| Stored {
            channels: vec![StoredChannel {
                id: "design".into(),
                name: "design".into(),
                about: about.into(),
                at_ms: at,
            }],
            ..Stored::default()
        };
        let (a, b) = (file(20, "later"), file(10, "earlier"));
        let got = channels(&[("alice", &a), ("bob", &b)]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].about, "earlier");
    }
}
