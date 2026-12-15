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

use psio::{PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::{BTreeMap, BTreeSet};
use teams_client_api::{Channel, Found, Line, Picture, Reaction, Thread, MAX_LINES, MAX_MEMBERS};

pub const TEXT: u8 = 0;
pub const EDIT: u8 = 1;
pub const REACT: u8 = 2;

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
/// of their own ([`EDIT`]: `target`, `text`), or a reaction put or taken
/// back ([`REACT`]: `target`, `emoji`, `on`).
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
    let mut all = Stored { v: 1, ..Stored::default() };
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
pub fn members(known: &[String], files: &[(&str, &Stored)]) -> Vec<String> {
    let mut all: BTreeSet<String> = known.iter().cloned().collect();
    for (_, file) in files {
        all.extend(file.members.iter().cloned());
    }
    all.into_iter().take(MAX_MEMBERS).collect()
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

/// Every message of `conv` as it is drawn, oldest first, answers in threads
/// included (a caller takes what it shows: [`shown`], [`thread`]).
pub fn fold(files: &Files, conv: &str, saved: &BTreeSet<String>) -> Vec<Line> {
    // The messages. Of two with one id the earlier stands (an id is 16
    // random bytes: a second one is somebody's copy).
    let mut lines: BTreeMap<&str, Line> = BTreeMap::new();
    for (author, entries) in files {
        for e in entries.iter().filter(|e| e.kind == TEXT && e.conv == conv) {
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
                    let Some(line) = lines.get_mut(e.target.as_str()) else { continue };
                    if line.author != *author || edited.get(e.target.as_str()).is_some_and(|at| *at >= e.at_ms) {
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
        let Some(line) = lines.get_mut(target) else { continue };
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
    let mut lines: Vec<Line> = all.into_iter().filter(|l| l.parent.is_empty() || l.also).collect();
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

/// The threads of a conversation that `me` wrote in or is mentioned in.
pub fn threads_of(conversation: &str, all: &[Line], me: &str) -> Vec<Found> {
    all.iter()
        .filter(|l| l.thread_count > 0)
        .filter_map(|root| {
            let replies: Vec<&Line> = all.iter().filter(|l| l.parent == root.id).collect();
            let mine = root.author == me || root.mentions.iter().any(|m| m == me) || replies.iter().any(|r| r.author == me);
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
        Entry { id: id.into(), conv: "dev".into(), at_ms: at, kind: TEXT, text: words.into(), ..Entry::default() }
    }
    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    #[test]
    fn lines_are_in_the_order_they_were_said_whoever_is_read_first() {
        let a = [text("a1", 10, "first"), text("a2", 30, "third")];
        let b = [text("b1", 20, "second")];
        let one = fold(&[("alice", &a), ("bob", &b)], "dev", &none());
        let other = fold(&[("bob", &b), ("alice", &a)], "dev", &none());
        assert_eq!(one, other);
        assert_eq!(one.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["first", "second", "third"]);
        assert_eq!(one[1].author, "bob");
    }

    #[test]
    fn only_the_author_s_own_file_changes_a_message_s_words() {
        let a = [text("a1", 10, "as written")];
        let forged = Entry { id: "x".into(), conv: "dev".into(), at_ms: 20, kind: EDIT, target: "a1".into(), text: "not what alice said".into(), ..Entry::default() };
        let lines = fold(&[("alice", &a), ("mallory", &[forged.clone()])], "dev", &none());
        assert_eq!((lines[0].text.as_str(), lines[0].edited), ("as written", false));
        // The same entry in alice's own file is her edit.
        let own = [a[0].clone(), forged];
        let lines = fold(&[("alice", &own)], "dev", &none());
        assert_eq!((lines[0].text.as_str(), lines[0].edited), ("not what alice said", true));
    }

    #[test]
    fn a_reaction_is_what_its_account_said_last() {
        let a = [text("a1", 10, "ship it")];
        let react = |at, on| Entry { id: format!("r{at}"), conv: "dev".into(), at_ms: at, kind: REACT, target: "a1".into(), emoji: "👍".into(), on, ..Entry::default() };
        let bob = [react(20, true), react(40, false), react(30, true)];
        let carol = [react(25, true)];
        let lines = fold(&[("alice", &a), ("bob", &bob), ("carol", &carol)], "dev", &none());
        assert_eq!(lines[0].reactions, vec![Reaction { emoji: "👍".into(), by: vec!["carol".into()] }]);
    }

    #[test]
    fn an_answer_is_in_its_thread_and_in_the_channel_only_if_also_sent_there() {
        let a = [text("a1", 10, "question")];
        let b = [
            Entry { parent: "a1".into(), ..text("b1", 20, "quiet answer") },
            Entry { parent: "a1".into(), also: true, ..text("b2", 30, "loud answer") },
        ];
        let all = fold(&[("alice", &a), ("bob", &b)], "dev", &none());
        let channel: Vec<String> = shown(all.clone()).into_iter().map(|l| l.text).collect();
        assert_eq!(channel, ["question", "loud answer"]);
        let t = thread(&all, "a1").unwrap();
        assert_eq!((t.root.thread_count, t.root.thread_last_ms, t.replies.len()), (2, 30, 2));
        assert_eq!(threads_of("dev", &all, "bob").len(), 1);
        assert_eq!(threads_of("dev", &all, "carol").len(), 0);
    }

    #[test]
    fn another_conversation_s_entries_are_not_in_this_one() {
        let a = [text("a1", 10, "here"), Entry { conv: "random".into(), ..text("a2", 20, "elsewhere") }];
        assert_eq!(fold(&[("alice", &a)], "dev", &none()).len(), 1);
    }

    #[test]
    fn a_channel_made_twice_is_one_channel_the_earlier() {
        let file = |at, about: &str| Stored { channels: vec![StoredChannel { id: "design".into(), name: "design".into(), about: about.into(), at_ms: at }], ..Stored::default() };
        let (a, b) = (file(20, "later"), file(10, "earlier"));
        let got = channels(&[("alice", &a), ("bob", &b)]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].about, "earlier");
    }
}
