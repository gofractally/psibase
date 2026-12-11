//! The rows, as they are stored: pssz records with a bound on every string
//! and list. A key's fields are not repeated in its value. A row that
//! changes often is a record of fixed-size fields and nothing else, so it
//! keeps its size and stays in the leaf page (SPEC.md, "How the rows are
//! divided").

use psio::{PsszPack, PsszUnpack, ToPsszSchema};

/// An account, as its number.
pub type Account = u64;

pub mod bound {
    pub const SLUG_MIN: usize = 3;
    pub const SLUG: usize = 24;
    pub const GLYPH: usize = 16;
    pub const NAME: usize = 48;
    pub const DESCRIPTION: usize = 500;
    pub const CATEGORY_NAME: usize = 32;
    pub const CATEGORY_DESCRIPTION: usize = 160;
    pub const CATEGORIES: u8 = 32;
    pub const TITLE: usize = 200;
    pub const BODY: usize = 8192;
    pub const TEXT: usize = 16384;
    pub const MENTIONS: usize = 8;
    pub const PINNED: usize = 8;
    pub const NOTIFS: u32 = 32;
    pub const POSTS: u32 = 10_000;
    pub const INVITE_SECONDS: u32 = 7 * 86_400;
    /// The most flags one staff action clears.
    pub const FLAGS_CLEARED: usize = 64;
}

/// `Community.flags`
pub mod policy {
    pub const MEMBERS_ONLY: u8 = 1;
    pub const INVITE_ONLY: u8 = 2;
    pub const MEMBERS_INVITE: u8 = 4;
    pub const ALL: u8 = 7;
}
pub mod role {
    pub const MEMBER: u8 = 0;
    pub const MODERATOR: u8 = 1;
    pub const ADMIN: u8 = 2;
    /// In `MemberDir` only: the member left or was banned.
    pub const LEFT: u8 = 255;
}
pub mod standing {
    pub const OK: u8 = 0;
    pub const SILENCED: u8 = 1;
    pub const BANNED: u8 = 2;
    pub const INVITED: u8 = 3;
}
pub mod topic_flag {
    pub const PINNED: u8 = 1;
    pub const CLOSED: u8 = 2;
    pub const UNLISTED: u8 = 8;
    pub const ALL: u8 = 11;
}
pub mod post_flag {
    pub const BROTLI: u8 = 1;
    pub const DELETED: u8 = 2;
    pub const HIDDEN: u8 = 4;
}
pub mod category_flag {
    pub const STAFF_ONLY: u8 = 1;
}
/// `Notif.kind`
pub mod notif {
    pub const REPLY: u8 = 1;
    pub const MENTION: u8 = 2;
    pub const LIKE: u8 = 3;
    pub const MODERATED: u8 = 5;
}
/// `ModLog.kind`
pub mod modlog {
    pub const HID_POST: u8 = 1;
    pub const SILENCED: u8 = 2;
    pub const BANNED: u8 = 3;
    pub const UNBANNED: u8 = 4;
    pub const ROLE: u8 = 5;
    pub const TOPIC_FLAGS: u8 = 6;
    pub const UNHID_POST: u8 = 7;
    pub const RESOLVED_FLAGS: u8 = 8;
    pub const UNSILENCED: u8 = 9;
    pub const OWNER: u8 = 10;
}

// ---------------------------------------------------------------- main
// Written by the chain thread. Read to decide whether an account may act.

/// key: none
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Config {
    pub next_community: u32,
}

/// key: id. Secondary key "by slug" (unique), whose value is the id.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Community {
    pub owner: Account,
    pub flags: u8,
    pub index_thread: u8,
    pub next_member: u32,
    #[psio(max = 24)]
    pub slug: String,
}

/// key: account, community. 10 bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Member {
    /// For an invitation: the inviter's.
    pub member_no: u32,
    pub role: u8,
    pub standing: u8,
    /// The end of a silence, or of an invitation.
    pub until: u32,
}

/// key: community, secret_hash
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct InviteLink {
    pub inviter: u32,
    pub uses_left: u16,
    pub expires: u32,
}

// --------------------------------------------------------------- index
// Written by the index service. Never read by the chain thread.

/// key: community. Rarely changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Meta {
    pub hue: u16,
    pub created: u32,
    #[psio(max = 16)]
    pub glyph: String,
    #[psio(max = 48)]
    pub name: String,
    #[psio(max = 500)]
    pub description: String,
}

/// key: community. Hot, 20 bytes. Secondary key "by size": (!members, community).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Stats {
    pub members: u32,
    /// Topics made so far: also the last topic id.
    pub topics: u32,
    pub posts: u32,
    pub last_activity: u32,
    /// Rises with every request applied.
    pub seq: u32,
}

/// key: community, category. Rarely changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Category {
    pub hue: u16,
    pub flags: u8,
    #[psio(max = 32)]
    pub name: String,
    #[psio(max = 160)]
    pub description: String,
}

/// key: community, category. Hot, 4 bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct CategoryStats {
    pub topics: u32,
}

/// key: community, member. 9 bytes. Secondary key "staff": (community, member) where role is 1 or 2.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct MemberDir {
    pub account: Account,
    pub role: u8,
}

/// key: community, member. Hot, 20 bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct MemberStats {
    pub topics: u32,
    pub posts: u32,
    pub likes_received: u32,
    pub last_post: u32,
    pub notif_seq: u32,
}

/// key: community, member, seq. Written once, 15 bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Notif {
    pub kind: u8,
    pub actor: u32,
    pub topic: u32,
    pub post: u16,
    pub time: u32,
}

/// key: community, topic. Rarely changes. Secondary key "pinned": (community, topic).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Topic {
    pub category: u8,
    pub flags: u8,
    pub author: u32,
    pub created: u32,
    #[psio(max = 200)]
    pub title: String,
}

/// key: community, topic. Hot, 31 bytes.
/// Secondary key "latest": (community, category, !bumped, topic), for a listed topic.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct TopicStats {
    pub category: u8,
    pub bumped: u32,
    pub replies: u16,
    pub likes: u32,
    pub last_poster: u32,
    /// The posters shown in the list; 0 is none.
    pub p1: u32,
    pub p2: u32,
    pub p3: u32,
    pub p4: u32,
}

/// key: community, topic, post. Written once; an edit, a hide or a delete writes it again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Post {
    pub flags: u8,
    pub author: u32,
    pub time: u32,
    pub reply_to: u16,
    pub edited: u32,
    /// The length the body decodes to.
    pub text_len: u16,
    #[psio(max = 8)]
    pub mentions: Vec<u32>,
    #[psio(max = 8192)]
    pub body: Vec<u8>,
}

/// key: community, topic, post. Hot, 8 bytes. Written with the post, so that
/// a like or a reply learns the author without reading the post's text.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct PostStats {
    pub author: u32,
    pub likes: u32,
}

/// key: community, topic, post, reporter
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Flag {
    pub reason: u8,
    pub time: u32,
}

/// key: community, seq (`Stats.seq` when written)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct ModLog {
    pub kind: u8,
    pub actor: u32,
    pub target: u32,
    pub topic: u32,
    pub post: u16,
    pub time: u32,
}

/// A post's text as its author's client sent it: Brotli, or plain where
/// that was not smaller. No node compresses or decompresses it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Body {
    pub brotli: bool,
    pub text_len: u16,
    #[psio(max = 8192)]
    pub bytes: Vec<u8>,
}
