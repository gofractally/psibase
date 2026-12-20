//! The interface of the Teams client plugin: everything its page and its
//! terminal view ask. A view draws what these answer and says what the
//! person did; it holds no key, opens no connection and reads no file.
//!
//! WHERE THINGS ARE KEPT. Teams has no service. What a person writes in a
//! team is a file in THEIR OWN files (`apps/<this app>/…`), sealed with a
//! secret only the team's members hold; a member reads the other members'
//! files of the same team. So every method that changes something is ONE
//! transaction of the signed-in person's, which stores their file again.
//!
//! All of it is for the app's own views; no other app's plugin is answered.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod typed;

/// The most characters of a team's and of a channel's name, and of one message.
pub const MAX_TEAM_NAME: usize = 40;
pub const MAX_CHANNEL_NAME: usize = 24;
pub const MAX_ABOUT: usize = 80;
pub const MAX_TEXT: usize = 4000;
/// The most pictures in one message, and the most bytes of one (it is made
/// smaller by the view before it is given to the plugin).
pub const MAX_PICTURES: usize = 4;
pub const MAX_PICTURE: usize = 512 * 1024;
/// The most members of a team, and the most lines a conversation answers
/// (the newest; older ones are not asked for yet).
pub const MAX_MEMBERS: usize = 64;
pub const MAX_LINES: usize = 500;

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Session {
    pub account: String,
    /// The person's name in Profiles; their account where they gave none
    /// or it was not read yet (`names`).
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TeamRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub about: String,
}

/// A team as its lists are drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Team {
    pub id: String,
    pub name: String,
    pub people: Vec<Person>,
    pub channels: Vec<Channel>,
    /// The teammates the person has a direct conversation with.
    pub direct: Vec<String>,
    /// Members whose files could not be read just now: what is shown may
    /// lack what they wrote.
    pub unread_from: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Picture {
    pub name: String,
    pub mime: String,
    /// Where it is, for [`api::Api::picture`]: the author's account and a
    /// name in their files of this team.
    pub author: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Reaction {
    pub emoji: String,
    pub by: Vec<String>,
}

/// A message as it is drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Line {
    pub id: String,
    pub author: String,
    pub at_ms: u64,
    pub text: String,
    pub edited: bool,
    pub mentions: Vec<String>,
    pub pictures: Vec<Picture>,
    pub reactions: Vec<Reaction>,
    /// The message this one answers, in its thread; empty: none.
    pub parent: String,
    /// An answer that was also sent to the conversation itself.
    pub also: bool,
    pub saved: bool,
    /// How many answers its thread has, when the last one was written and by whom they are.
    pub thread_count: u32,
    pub thread_last_ms: u64,
    pub thread_people: Vec<String>,
    /// Some: this line is no message: `author` set how long the
    /// conversation keeps its messages, to this many days (0: forever).
    pub history_days: Option<u32>,
}

/// How long a conversation keeps its messages, and what that means for
/// the person's own storage.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct History {
    /// 0: forever.
    pub days: u32,
    /// Who may change it: a channel's maker and the team's; in a direct
    /// conversation, the two.
    pub managers: Vec<String>,
    pub may_change: bool,
    /// Bytes of the person's own files that hold what they said here
    /// (pictures not counted).
    pub used_bytes: u64,
    /// How many things the person said here are past the limit and still
    /// in their files.
    pub past_limit: u32,
}

/// The days a conversation may keep its messages (0: forever).
pub const KEEP_DAYS: [u32; 6] = [0, 365, 90, 30, 7, 1];

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Thread {
    pub root: Line,
    pub replies: Vec<Line>,
}

/// A line of the Threads and Saved lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Found {
    pub conversation: String,
    pub line: Line,
    /// For a thread: its newest answer.
    pub last: Option<Line>,
}

/// How many messages of a conversation the person has not viewed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Unread {
    /// A channel's id, or `@account`.
    pub conversation: String,
    pub count: u32,
}

/// A picture given with a message: its bytes as the view made them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NewPicture {
    pub name: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NewMessage {
    pub text: String,
    pub mentions: Vec<String>,
    pub pictures: Vec<NewPicture>,
    pub parent: String,
    pub also: bool,
}

/// WHAT ONE OPEN PAGE SAYS TO A TEAMMATE'S OPEN PAGE, with no transaction
/// (the dock's introducer carries it while both are there): only "I wrote
/// something: read my files again". It names no team, no conversation and
/// no words; the node that passes it on learns that one account nudged
/// another and nothing else. Who it is from is the node's word, never the
/// note's. The receiver reads the files of the teams it shares with the
/// sender; a note from somebody who is in none of its teams does nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wrote {
    /// Always 1.
    pub v: u8,
}

psibase_client_plugin::messages! {
    /// The app's live notes: the file `/message-schema` of its site says
    /// these, and the dock passes nothing else for the app.
    pub enum TeamsWire: app = "teams", version = 1 {
        clear Wrote("wrote") => Wrote, max = 16;
    }
}

interface! {
    pub trait Api = "teams" {
        fn login(user: String, service: String, chain: String);

        /// Who is signed in.
        fn session() -> Session;
        /// The teams the person is in.
        fn teams() -> Vec<TeamRef>;
        /// A team's lists. None: the person is not in it.
        fn team(team: String) -> Option<Team>;
        /// Reads the names of the team's members from Profiles. The answer:
        /// whether a name that is shown changed. This is the one call that
        /// may wait for the person (Profiles asks them once whether this app
        /// may show names and pictures); `session` and `team` never do, and
        /// show an account by its account until a name is held. Fails where
        /// the person said no.
        fn names(team: String) -> bool;
        /// Reads every member's file of the team again. The answer: whether
        /// anything changed.
        fn refresh(team: String) -> bool;

        /// The lines of a conversation, oldest first (the newest
        /// [`MAX_LINES`]). `conversation`: a channel's id, or `@account`.
        /// An answer in a thread is in it only if it was also sent there.
        fn lines(team: String, conversation: String) -> Vec<Line>;
        fn thread(team: String, conversation: String, root: String) -> Option<Thread>;
        /// Every thread of the team the person wrote in or is mentioned in.
        fn threads(team: String) -> Vec<Found>;
        fn saved(team: String) -> Vec<Found>;
        /// A picture's bytes. None: its author's files do not have it now.
        fn picture(team: String, author: String, file: String) -> Option<Vec<u8>>;
        /// How long a conversation keeps its messages.
        fn history(team: String, conversation: String) -> History;
        /// How many messages of each of the team's conversations the person
        /// has not viewed: the conversations that hold any. Whatever a
        /// teammate wrote to the person is read for it.
        fn unread(team: String) -> Vec<Unread>;
        /// THE PERSON IS LOOKING AT THE CONVERSATION and has seen it as far
        /// as `line` (a line's id: the newest one the view drew). Everything
        /// that stands at or before it there is read from now on. A view
        /// says this only while it is shown to the person; nothing else
        /// reads a message. How far each conversation was read is kept on
        /// this device, by the plugin and nowhere else. Answers whether
        /// that read anything new.
        fn mark_read(team: String, conversation: String, line: String) -> bool;
        /// What waits for the person in Teams, for the app's icon
        /// (`psibase_client_plugin::badge`). `count`: the conversations
        /// addressed to them that hold something they have not viewed: a
        /// direct conversation, and a channel where a message they have not
        /// viewed mentions them. Each is one, however many messages it
        /// holds. A notice for each of the newest of them. Answered when
        /// every team was read once; as of the last time the teammates'
        /// files were read. Nothing could be read on this device: 0 and no
        /// notices. Answered to this app's own view only.
        fn badge() -> psibase_client_plugin::badge::Badge;

        /// A live note arrived from `from` (the node's word for who sent
        /// it). Answers whether it was taken: a note of this app's from
        /// somebody the person shares a team with.
        fn heard(from: String, bytes: Vec<u8>) -> bool;

        // ---- each of these is one transaction of the person's own ----
        fn send(team: String, conversation: String, message: NewMessage) -> String;
        fn edit(team: String, conversation: String, line: String, text: String) -> String;
        /// Puts the person's reaction on a line, or takes it back if it is there.
        fn react(team: String, conversation: String, line: String, emoji: String) -> String;
        fn save(team: String, line: String, on: bool) -> String;
        /// Makes a team with one channel, `general`. Answers its id.
        fn create_team(name: String) -> String;
        /// Answers the channel's id.
        /// `keep_days`: how long it keeps its messages (0: forever).
        fn create_channel(team: String, name: String, about: String, keep_days: u32) -> String;
        /// Sets how long a conversation keeps its messages, one of
        /// [`KEEP_DAYS`]. What is older is left out for everyone from now
        /// on and does not come back. Answers a sentence.
        fn set_history(team: String, conversation: String, days: u32) -> String;
        /// Takes what the person said in the conversation that is past its
        /// limit out of their own files, and the pictures that went with
        /// it: one transaction for each part of the file that holds some.
        /// Only on the person's own press. Answers a sentence.
        fn free_space(team: String, conversation: String) -> String;
        /// Puts an invitation for `account` in the person's own files,
        /// sealed so that only that account opens it. Answers a sentence.
        fn invite(team: String, account: String) -> String;
        /// Looks in `inviter`'s files for an invitation to the person and
        /// joins the team it names. Answers the team's id.
        fn join(inviter: String) -> String;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "teams.events" {
            /// What is shown of this team may have changed: read it again.
            fn changed(team: String);
            /// The list of teams changed.
            fn teams_changed();
            /// What `badge()` answers is another value now: the whole of it.
            fn badge_changed(badge: psibase_client_plugin::badge::Badge);
            /// The person wrote something: a page that is open sends this
            /// live note to those of `to` who are there now.
            fn tell(to: Vec<String>, bytes: Vec<u8>);
        }
    }
}

#[cfg(test)]
mod tests {
    use psibase_client_plugin::message::Messages;

    /// The site serves `/message-schema` from a file of the package (`../../site-settings/message-schema`): it is
    /// what the notes above pack to, byte for byte. After changing a note, write it again:
    /// `cargo run -p teams-client-api --example message-schema > Teams/site-settings/message-schema`.
    #[test]
    fn the_site_s_message_schema_is_what_the_notes_pack_to() {
        assert_eq!(
            &include_bytes!("../../../site-settings/message-schema")[..],
            &super::TeamsWire::published()[..]
        );
    }
}
