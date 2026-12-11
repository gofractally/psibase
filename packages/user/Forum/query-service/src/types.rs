//! What the queries return: each type a GraphQL object on psio's engine
//! (`psio::GraphqlObject`), its fields named in camelCase.

/// A member of a community: its number there and its account.
#[derive(psio::GraphqlObject, Clone, Default)]
pub struct MemberRef {
    pub no: u32,
    /// Empty: no such member.
    pub account: String,
}

#[derive(psio::GraphqlObject)]
pub struct Community {
    pub id: u32,
    pub slug: String,
    pub name: String,
    pub glyph: String,
    pub hue: u16,
    pub description: String,
    pub created: u32,
    pub owner: String,
    pub members_only: bool,
    pub invite_only: bool,
    pub members_invite: bool,
    pub members: u32,
    pub topics: u32,
    pub posts: u32,
    pub last_activity: u32,
    /// Rises with every change to the community's content.
    pub seq: u32,
}

#[derive(psio::GraphqlObject)]
pub struct Category {
    pub id: u8,
    pub name: String,
    pub description: String,
    pub hue: u16,
    pub staff_only: bool,
    pub topics: u32,
}

/// An account's place in a community. `standing`: 0 ok, 1 silenced until
/// `until`, 2 banned, 3 invited until `until` (`member_no` is then the
/// inviter's). `role`: 0 member, 1 moderator, 2 admin.
#[derive(psio::GraphqlObject)]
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
}

#[derive(psio::GraphqlObject)]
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
    /// At most 4: the first poster, then others in order of arrival.
    pub posters: Vec<MemberRef>,
}

#[derive(psio::GraphqlObject)]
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
    /// Whether `body` is Brotli; plain text otherwise.
    pub brotli: bool,
    /// The length `body` decodes to.
    pub text_len: u16,
    /// The text as its author's client sent it, in hex. Empty for a
    /// deleted post, and for a hidden one unless staff or its author asks.
    pub body: String,
    pub mentions: Vec<MemberRef>,
    pub likes: u32,
    /// Whether the asker liked it.
    pub liked: bool,
}

#[derive(psio::GraphqlObject)]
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

/// One post of a member's, newest first.
#[derive(psio::GraphqlObject)]
pub struct PostRef {
    pub topic: u32,
    pub post: u16,
    pub time: u32,
    pub title: String,
}

/// `kind`: 1 a reply to you, 2 a mention, 3 a like, 5 a staff action on your post.
#[derive(psio::GraphqlObject)]
pub struct Notification {
    pub seq: u32,
    pub kind: u8,
    pub actor: MemberRef,
    pub topic: u32,
    pub post: u16,
    pub time: u32,
    pub title: String,
}

#[derive(psio::GraphqlObject)]
pub struct Flag {
    pub topic: u32,
    pub post: u16,
    pub reporter: MemberRef,
    pub reason: u8,
    pub time: u32,
    pub title: String,
}

/// A staff action. `kind`: `forum_core::rows::modlog`.
#[derive(psio::GraphqlObject)]
pub struct LogEntry {
    pub seq: u32,
    pub kind: u8,
    pub actor: MemberRef,
    pub target: MemberRef,
    pub topic: u32,
    pub post: u16,
    pub time: u32,
}
