//! The interface of Forum's client plugin (`forum`'s `/client/client-plugin.wasm`).
//!
//! The plugin's API is the UI: a view draws what these calls return and
//! sends what the user does, and holds no logic of its own. Every list
//! that can grow is a connection, read a page at a time with the cursors
//! the query service gives; the view never builds a cursor.
//!
//! What the plugin does that the node does not:
//! - A POST'S TEXT IS COMPRESSED HERE, with Brotli, before the transaction
//!   is built, and kept only where it is smaller than the text; and it is
//!   decompressed here, to at most the stated length. A view sees text.
//! - Read marks, drafts and the last notification seen are kept on the
//!   device, in the plugin's persistent tables. Reading costs no transaction.
//! - Names, pictures and bios come from the Profiles app's plugin, with
//!   the user's permission; Forum keeps no copy.
//!
//! Account names are plain account names here (`alice`); a view shows
//! every one through its one account component, with the `@`. A display
//! name from a profile is never styled as an account. A post's `mentions`
//! are the only accounts a view may style inside a post's text.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "forum";

/// A member of a community: its number there and its account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MemberRef {
    pub no: u32,
    /// Empty: no such member.
    pub account: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Community {
    pub id: u32,
    pub slug: String,
    pub name: String,
    /// An emoji or a few letters, drawn on `hue`.
    pub glyph: String,
    pub hue: u16,
    pub description: String,
    /// Seconds since 1970, as every time here.
    pub created: u32,
    pub owner: String,
    pub members_only: bool,
    pub invite_only: bool,
    pub members_invite: bool,
    pub members: u32,
    pub topics: u32,
    pub posts: u32,
    pub last_activity: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Category {
    pub id: u8,
    pub name: String,
    pub description: String,
    pub hue: u16,
    pub staff_only: bool,
    pub topics: u32,
}

/// The signed-in user's place in a community. `standing`: 0 ok, 1 silenced
/// until `until`, 2 banned, 3 invited until `until` (`member_no` is then
/// the inviter's). `role`: 0 member, 1 moderator, 2 admin.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Membership {
    pub community: u32,
    pub slug: String,
    pub name: String,
    pub glyph: String,
    pub hue: u16,
    pub member_no: u32,
    pub role: u8,
    pub standing: u8,
    pub until: u32,
    pub owner: bool,
    /// Notifications of this community the user has not seen.
    pub unseen: u32,
}

/// A community's front page: what every screen of it needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CommunityView {
    pub community: Community,
    /// Whether the user may read its topics: it is public, or the user is a member.
    pub readable: bool,
    /// At most 32. Empty when not readable.
    pub categories: Vec<Category>,
    /// At most 8. Empty when not readable.
    pub pinned: Vec<Topic>,
    /// The first page of its admins and moderators.
    pub staff: Vec<Member>,
    /// None: the user is not signed in, or has no place here.
    pub membership: Option<Membership>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Topic {
    pub id: u32,
    pub category: u8,
    pub title: String,
    pub pinned: bool,
    pub closed: bool,
    pub unlisted: bool,
    pub author: MemberRef,
    pub created: u32,
    pub bumped: u32,
    pub replies: u16,
    pub likes: u32,
    pub last_poster: MemberRef,
    /// At most 4.
    pub posters: Vec<MemberRef>,
    /// The highest post number the user has seen on this device; 0 for a
    /// topic never opened. `replies + 1 - read` posts are unread.
    pub read: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Post {
    pub number: u16,
    pub author: MemberRef,
    pub time: u32,
    /// 0: the topic.
    pub reply_to: u16,
    /// 0: never.
    pub edited: u32,
    pub deleted: bool,
    pub hidden: bool,
    /// The text (Markdown), decompressed. Empty for a deleted post, for a
    /// hidden one the user may not see, and where `unreadable`.
    pub text: String,
    /// The stored body did not decode to its stated length.
    pub unreadable: bool,
    /// The only accounts a view may style as accounts inside `text`.
    pub mentions: Vec<MemberRef>,
    pub likes: u32,
    pub liked: bool,
    /// Bytes of text, and bytes stored for it.
    pub text_len: u16,
    pub stored_len: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Member {
    pub no: u32,
    pub account: String,
    /// 0 member, 1 moderator, 2 admin, 255 left.
    pub role: u8,
    pub topics: u32,
    pub posts: u32,
    pub likes_received: u32,
    pub last_post: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PostRef {
    pub topic: u32,
    pub post: u16,
    pub time: u32,
    pub title: String,
}

/// `kind`: 1 a reply to you, 2 a mention, 3 a like, 5 a staff action on your post.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Notification {
    pub community: u32,
    pub seq: u32,
    pub kind: u8,
    pub actor: MemberRef,
    pub topic: u32,
    pub post: u16,
    pub time: u32,
    pub title: String,
    pub seen: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Flag {
    pub topic: u32,
    pub post: u16,
    pub reporter: MemberRef,
    pub reason: u8,
    pub time: u32,
    pub title: String,
}

/// A staff action. `kind`: 1 hid a post, 2 silenced, 3 banned, 4 unbanned,
/// 5 set a role (`post` is the role), 6 set a topic's flags (`post` is the
/// flags), 7 showed a post again, 8 resolved flags, 9 ended a silence,
/// 10 handed the community on.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct LogEntry {
    pub seq: u32,
    pub kind: u8,
    pub actor: MemberRef,
    pub target: MemberRef,
    pub topic: u32,
    pub post: u16,
    pub time: u32,
}

/// What an account says of itself, from the Profiles app.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    /// Empty: none given, or Profiles may not be read.
    pub display_name: String,
    pub bio: String,
    /// The whole address of its picture; empty for none.
    pub avatar: String,
}

/// What is to be said in a new community or a changed one.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Meta {
    pub name: String,
    pub glyph: String,
    pub hue: u16,
    pub description: String,
}

/// A text to draw: a post's Markdown, and the accounts it carries
/// (`Post::mentions`): the only names drawn as accounts in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Written {
    pub text: String,
    pub mentions: Vec<String>,
}

/// Who wrote a post of the topic, as the view has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wrote {
    pub number: u16,
    pub author: String,
}

interface! {
    pub trait Api = "forum" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // ---- reading: no transaction ----

        /// Communities, largest first.
        fn communities(page: Page) -> Connection<Community>;
        /// The user's communities and the invitations that wait.
        fn my_communities(page: Page) -> Connection<Membership>;
        /// A community by its address; none if there is none.
        fn community(slug: String) -> Option<CommunityView>;
        /// Listed topics, most recent activity first; of one category, or (0) of all.
        fn topics(community: u32, category: u8, page: Page) -> Connection<Topic>;
        fn topic(community: u32, topic: u32) -> Option<Topic>;
        /// A topic's posts, in order.
        fn posts(community: u32, topic: u32, page: Page) -> Connection<Post>;
        fn likes(community: u32, topic: u32, post: u16, page: Page) -> Connection<MemberRef>;
        /// Members, in the order they joined.
        fn members(community: u32, page: Page) -> Connection<Member>;
        fn member(community: u32, account: String) -> Option<Member>;
        /// A member's posts, newest first.
        fn member_posts(community: u32, member: u32, page: Page) -> Connection<PostRef>;
        /// The user's notifications in one community, newest first.
        fn notifications(community: u32, page: Page) -> Connection<Notification>;
        /// The open flags. Staff.
        fn review_queue(community: u32, page: Page) -> Connection<Flag>;
        /// Staff actions, newest first. Staff.
        fn staff_log(community: u32, page: Page) -> Connection<LogEntry>;
        /// An account's name, words and picture, from Profiles.
        fn person(account: String) -> Person;

        /// Each text as HTML the view may put into its page: Markdown, read
        /// and cleaned HERE (`markdown.rs`), so that nothing its writer
        /// typed is an element, an attribute or an address of the page's
        /// unless it is one a post may use. In the same order as `texts`.
        /// `topic_link`: the address of this topic's posts, to which a
        /// post's number is added; a block quote that begins with a link
        /// to one of them is a quote of that post, and is headed by THAT
        /// POST'S AUTHOR as `authors` has it (never by a name in the text).
        /// Nothing is asked of anybody: no query, no transaction.
        fn render(texts: Vec<Written>, topic_link: String, authors: Vec<Wrote>) -> Vec<String>;

        // ---- on the device: no transaction ----

        /// The user has seen the topic up to this post.
        fn mark_read(community: u32, topic: u32, post: u16);
        /// The user has seen the community's notifications up to now.
        fn mark_seen(community: u32);
        /// A draft: of a reply (`topic`), or (topic 0) of a new topic. Empty text removes it.
        fn save_draft(community: u32, topic: u32, title: String, text: String);
        /// The draft's title and text; both empty for none.
        fn draft(community: u32, topic: u32) -> (String, String);

        // ---- commands: one transaction each; its id ----

        /// The new community's address is `slug`. The user is its owner.
        fn create_community(slug: String, meta: Meta, members_only: bool, invite_only: bool, members_invite: bool) -> String;
        fn set_policy(community: u32, members_only: bool, invite_only: bool, members_invite: bool) -> String;
        fn set_meta(community: u32, meta: Meta) -> String;
        /// Makes or changes category `category`, 1 to 32.
        fn set_category(community: u32, category: u8, name: String, description: String, hue: u16, staff_only: bool) -> String;
        fn remove_category(community: u32, category: u8) -> String;
        fn transfer_ownership(community: u32, to: String) -> String;
        fn join(community: u32) -> String;
        fn leave(community: u32) -> String;
        fn invite(community: u32, account: String) -> String;
        fn accept_invite(community: u32) -> String;
        fn decline_invite(community: u32) -> String;
        /// Makes a link good for `uses` joins and `days` days. The link's
        /// secret: what follows `#` in `/c/<slug>/join#<secret>`.
        fn create_invite_link(community: u32, uses: u16, days: u16) -> String;
        fn join_with_link(community: u32, secret: String) -> String;
        /// 0 member, 1 moderator, 2 admin.
        fn set_role(community: u32, account: String, role: u8) -> String;
        /// For `days` days; 0 ends a silence.
        fn silence(community: u32, account: String, days: u16) -> String;
        fn ban(community: u32, account: String) -> String;
        fn unban(community: u32, account: String) -> String;
        fn new_topic(community: u32, category: u8, title: String, text: String) -> String;
        /// `reply_to` 0: the topic. `mentions`: the accounts the composer
        /// inserted when the user picked them, at most 8.
        fn reply(community: u32, topic: u32, reply_to: u16, mentions: Vec<String>, text: String) -> String;
        fn edit_post(community: u32, topic: u32, post: u16, text: String) -> String;
        fn edit_topic(community: u32, topic: u32, title: String, category: u8) -> String;
        fn delete_post(community: u32, topic: u32, post: u16) -> String;
        fn like(community: u32, topic: u32, post: u16, on: bool) -> String;
        /// `reason`: 1 spam, 2 off topic, 3 inappropriate, 4 something else.
        fn flag(community: u32, topic: u32, post: u16, reason: u8) -> String;
        fn set_topic_flags(community: u32, topic: u32, pinned: bool, closed: bool, unlisted: bool) -> String;
        fn hide_post(community: u32, topic: u32, post: u16, hidden: bool) -> String;
        fn resolve_flags(community: u32, topic: u32, post: u16) -> String;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "forum.events" {
            /// Something a list or a topic shows changed: a view that shows
            /// this community (and, where `topic` is not 0, this topic) asks
            /// again for what it shows.
            fn changed(community: u32, topic: u32);
            /// The user's notifications in a community changed.
            fn noticed(community: u32);
            /// The user's own place in a community changed.
            fn membership_changed(community: u32);
            /// A community's name, icon, description, categories or access changed.
            fn settings_changed(community: u32);
            /// A read mark, a draft or what was seen changed on this device.
            fn local_changed(community: u32);
        }
    }
}
