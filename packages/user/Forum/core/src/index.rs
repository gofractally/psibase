//! The index: everything a reader sees, built from the requests the chain
//! thread stamps. It trusts the stamp (who, with what role) and reads
//! nothing of the chain thread's tables.
//!
//! One fact is one row. What changes often is a fixed-size row that is
//! overwritten in place; a post's text is written once and not read again
//! by anything that happens after it.

use crate::keys;
use crate::rows::*;
use crate::store::{get, has, put, set, Read, Store};
use crate::Refused;

/// Who acts, as the chain thread found them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Who {
    pub member: u32,
    pub role: u8,
}

impl Who {
    pub fn staff(&self) -> bool {
        self.role == role::MODERATOR || self.role == role::ADMIN
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Created {
        account: Account,
        hue: u16,
        glyph: String,
        name: String,
        description: String,
    },
    Joined {
        member: u32,
        account: Account,
    },
    Left {
        member: u32,
    },
    RoleSet {
        member: u32,
        role: u8,
        kind: u8,
    },
    /// A silence, a ban or their end: the staff log only.
    Moderated {
        kind: u8,
        target: u32,
    },
    MetaSet {
        hue: u16,
        glyph: String,
        name: String,
        description: String,
    },
    CategorySet {
        category: u8,
        hue: u16,
        flags: u8,
        name: String,
        description: String,
    },
    CategoryRemoved {
        category: u8,
    },
    NewTopic {
        category: u8,
        title: String,
        body: Body,
    },
    Reply {
        topic: u32,
        reply_to: u16,
        mentions: Vec<u32>,
        body: Body,
    },
    EditPost {
        topic: u32,
        post: u16,
        body: Body,
    },
    EditTopic {
        topic: u32,
        title: String,
        category: u8,
    },
    DeletePost {
        topic: u32,
        post: u16,
    },
    Like {
        topic: u32,
        post: u16,
        on: bool,
    },
    Flag {
        topic: u32,
        post: u16,
        reason: u8,
    },
    SetTopicFlags {
        topic: u32,
        flags: u8,
    },
    HidePost {
        topic: u32,
        post: u16,
        hidden: bool,
    },
    ResolveFlags {
        topic: u32,
        post: u16,
    },
}

/// What a request did that the chain thread reports to open pages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The topic that changed; 0 for none.
    pub topic: u32,
    pub post: u16,
    /// The accounts whose notifications changed.
    pub noticed: Vec<Account>,
}

/// The likes of a post at which its author is told.
const LIKES_TOLD: [u32; 6] = [1, 5, 10, 25, 50, 100];

fn check_body(body: &Body) -> Result<(), Refused> {
    if body.bytes.len() > bound::BODY || body.text_len as usize > bound::TEXT {
        return Err("a post is too long");
    }
    if body.text_len == 0 || body.bytes.is_empty() {
        return Err("a post has text");
    }
    if !body.brotli && body.bytes.len() != body.text_len as usize {
        return Err("text_len is not the text's length");
    }
    Ok(())
}

fn check_meta(glyph: &str, name: &str, description: &str) -> Result<(), Refused> {
    if name.is_empty() || name.len() > bound::NAME {
        return Err("a name is 1 to 48 bytes");
    }
    if glyph.len() > bound::GLYPH || description.len() > bound::DESCRIPTION {
        return Err("the icon or the description is too long");
    }
    Ok(())
}

fn stats_of(store: &impl Read, community: u32) -> Result<Stats, Refused> {
    get(store, &keys::stats(community)).ok_or("no such community")
}

/// A member's counters; none yet is all zero.
fn member_stats(store: &impl Read, community: u32, member: u32) -> MemberStats {
    get(store, &keys::member_stats(community, member)).unwrap_or_default()
}

/// One notification row for `to`, the oldest beyond the last 32 removed.
fn notify(store: &mut impl Store, community: u32, to: u32, row: Notif, out: &mut Outcome) {
    if to == 0 || to == row.actor {
        return;
    }
    let Some(dir) = get::<MemberDir>(store, &keys::member_dir(community, to)) else {
        return;
    };
    if dir.role == role::LEFT {
        return;
    }
    let mut stats = member_stats(store, community, to);
    stats.notif_seq += 1;
    put(store, &keys::notif(community, to, stats.notif_seq), &row);
    if stats.notif_seq > bound::NOTIFS {
        store.remove(&keys::notif(community, to, stats.notif_seq - bound::NOTIFS));
    }
    put(store, &keys::member_stats(community, to), &stats);
    if !out.noticed.contains(&dir.account) {
        out.noticed.push(dir.account);
    }
}

fn log(store: &mut impl Store, community: u32, seq: u32, entry: ModLog) {
    put(store, &keys::mod_log(community, seq), &entry);
}

fn resize(store: &mut impl Store, community: u32, stats: &mut Stats, members: u32) {
    store.remove(&keys::by_size(stats.members, community));
    stats.members = members;
    put(store, &keys::by_size(members, community), &community);
}

/// A listed topic's two places in the lists: its category's and the community's.
fn list(store: &mut impl Store, community: u32, category: u8, bumped: u32, topic: u32) {
    set(store, &keys::latest(community, category, bumped, topic));
    set(store, &keys::latest_all(community, bumped, topic));
}

fn unlist(store: &mut impl Store, community: u32, category: u8, bumped: u32, topic: u32) {
    store.remove(&keys::latest(community, category, bumped, topic));
    store.remove(&keys::latest_all(community, bumped, topic));
}

fn write_post(
    store: &mut impl Store,
    community: u32,
    topic: u32,
    number: u16,
    who: &Who,
    now: u32,
    reply_to: u16,
    mentions: Vec<u32>,
    body: Body,
) {
    let row = Post {
        flags: if body.brotli { post_flag::BROTLI } else { 0 },
        author: who.member,
        time: now,
        reply_to,
        edited: 0,
        text_len: body.text_len,
        mentions,
        body: body.bytes,
    };
    put(store, &keys::post(community, topic, number), &row);
    put(
        store,
        &keys::post_stats(community, topic, number),
        &PostStats {
            author: who.member,
            likes: 0,
        },
    );
    set(
        store,
        &keys::by_author(community, who.member, now, topic, number),
    );
}

/// Whether post `number` of the topic exists: posts are numbered from 1
/// and none is ever removed.
fn post_exists(stats: &TopicStats, number: u16) -> bool {
    number >= 1 && number as u32 <= stats.replies as u32 + 1
}

fn clear_flags(store: &mut impl Store, community: u32, topic: u32, post: u16) {
    let prefix = keys::flags_of(community, topic, post);
    for _ in 0..bound::FLAGS_CLEARED {
        match store.next(&prefix, prefix.len()) {
            Some((key, _)) => store.remove(&key),
            None => break,
        }
    }
}

/// Applies one request. Refused: nothing was written.
pub fn apply(
    store: &mut impl Store,
    community: u32,
    who: Who,
    now: u32,
    request: Request,
) -> Result<Outcome, Refused> {
    let mut out = Outcome::default();
    if let Request::Created {
        account,
        hue,
        glyph,
        name,
        description,
    } = request
    {
        check_meta(&glyph, &name, &description)?;
        put(
            store,
            &keys::meta(community),
            &Meta {
                hue,
                created: now,
                glyph,
                name,
                description,
            },
        );
        put(
            store,
            &keys::stats(community),
            &Stats {
                members: 1,
                topics: 0,
                posts: 0,
                last_activity: now,
                seq: 1,
            },
        );
        put(store, &keys::by_size(1, community), &community);
        put(
            store,
            &keys::member_dir(community, 1),
            &MemberDir {
                account,
                role: role::ADMIN,
            },
        );
        set(store, &keys::staff(community, 1));
        put(
            store,
            &keys::category(community, 1),
            &Category {
                hue,
                flags: 0,
                name: "General".to_string(),
                description: String::new(),
            },
        );
        put(
            store,
            &keys::category_stats(community, 1),
            &CategoryStats::default(),
        );
        return Ok(out);
    }
    let mut stats = stats_of(store, community)?;
    stats.seq += 1;
    match request {
        Request::Created { .. } => unreachable!(),
        Request::Joined { member, account } => {
            put(
                store,
                &keys::member_dir(community, member),
                &MemberDir {
                    account,
                    role: role::MEMBER,
                },
            );
            let members = stats.members + 1;
            resize(store, community, &mut stats, members);
        }
        Request::Left { member } => {
            let key = keys::member_dir(community, member);
            let mut dir: MemberDir = get(store, &key).ok_or("no such member")?;
            if dir.role != role::LEFT {
                store.remove(&keys::staff(community, member));
                dir.role = role::LEFT;
                put(store, &key, &dir);
                let members = stats.members.saturating_sub(1);
                resize(store, community, &mut stats, members);
            }
        }
        Request::RoleSet {
            member,
            role: new,
            kind,
        } => {
            let key = keys::member_dir(community, member);
            let mut dir: MemberDir = get(store, &key).ok_or("no such member")?;
            dir.role = new;
            put(store, &key, &dir);
            if new == role::MEMBER {
                store.remove(&keys::staff(community, member));
            } else {
                set(store, &keys::staff(community, member));
            }
            log(
                store,
                community,
                stats.seq,
                ModLog {
                    kind,
                    actor: who.member,
                    target: member,
                    topic: 0,
                    post: new as u16,
                    time: now,
                },
            );
        }
        Request::Moderated { kind, target } => {
            log(
                store,
                community,
                stats.seq,
                ModLog {
                    kind,
                    actor: who.member,
                    target,
                    topic: 0,
                    post: 0,
                    time: now,
                },
            );
        }
        Request::MetaSet {
            hue,
            glyph,
            name,
            description,
        } => {
            check_meta(&glyph, &name, &description)?;
            let created =
                get::<Meta>(store, &keys::meta(community)).map_or(now, |meta| meta.created);
            put(
                store,
                &keys::meta(community),
                &Meta {
                    hue,
                    created,
                    glyph,
                    name,
                    description,
                },
            );
        }
        Request::CategorySet {
            category,
            hue,
            flags,
            name,
            description,
        } => {
            if category == 0 || category > bound::CATEGORIES {
                return Err("a category is 1 to 32");
            }
            if name.is_empty()
                || name.len() > bound::CATEGORY_NAME
                || description.len() > bound::CATEGORY_DESCRIPTION
            {
                return Err("a category's name is 1 to 32 bytes, its description at most 160");
            }
            put(
                store,
                &keys::category(community, category),
                &Category {
                    hue,
                    flags: flags & category_flag::STAFF_ONLY,
                    name,
                    description,
                },
            );
            if !has(store, &keys::category_stats(community, category)) {
                put(
                    store,
                    &keys::category_stats(community, category),
                    &CategoryStats::default(),
                );
            }
        }
        Request::CategoryRemoved { category } => {
            let count: CategoryStats =
                get(store, &keys::category_stats(community, category)).ok_or("no such category")?;
            if count.topics != 0 {
                return Err("the category has topics");
            }
            store.remove(&keys::category(community, category));
            store.remove(&keys::category_stats(community, category));
        }
        Request::NewTopic {
            category,
            title,
            body,
        } => {
            check_body(&body)?;
            if title.is_empty() || title.len() > bound::TITLE {
                return Err("a title is 1 to 200 bytes");
            }
            let kind: Category =
                get(store, &keys::category(community, category)).ok_or("no such category")?;
            if kind.flags & category_flag::STAFF_ONLY != 0 && !who.staff() {
                return Err("only staff start topics in this category");
            }
            stats.topics += 1;
            stats.posts += 1;
            stats.last_activity = now;
            let id = stats.topics;
            put(
                store,
                &keys::topic(community, id),
                &Topic {
                    category,
                    flags: 0,
                    author: who.member,
                    created: now,
                    title,
                },
            );
            let counters = TopicStats {
                category,
                bumped: now,
                last_poster: who.member,
                p1: who.member,
                ..Default::default()
            };
            put(store, &keys::topic_stats(community, id), &counters);
            list(store, community, category, now, id);
            write_post(store, community, id, 1, &who, now, 0, Vec::new(), body);
            let mut count: CategoryStats =
                get(store, &keys::category_stats(community, category)).unwrap_or_default();
            count.topics += 1;
            put(store, &keys::category_stats(community, category), &count);
            let mut mine = member_stats(store, community, who.member);
            mine.topics += 1;
            mine.posts += 1;
            mine.last_post = now;
            put(store, &keys::member_stats(community, who.member), &mine);
            out.topic = id;
            out.post = 1;
        }
        Request::Reply {
            topic,
            reply_to,
            mentions,
            body,
        } => {
            check_body(&body)?;
            if mentions.len() > bound::MENTIONS {
                return Err("at most 8 mentions");
            }
            let mut about: Topic =
                get(store, &keys::topic(community, topic)).ok_or("no such topic")?;
            if about.flags & topic_flag::CLOSED != 0 {
                return Err("the topic is closed");
            }
            let mut counters: TopicStats =
                get(store, &keys::topic_stats(community, topic)).ok_or("no such topic")?;
            if reply_to != 0 && !post_exists(&counters, reply_to) {
                return Err("no such post to reply to");
            }
            let number = counters.replies + 2;
            // Whom the reply answers: from the 8-byte counter row, not the post.
            let answered = match reply_to {
                0 => 0,
                1 => about.author,
                _ => get::<PostStats>(store, &keys::post_stats(community, topic, reply_to))
                    .map_or(0, |post| post.author),
            };
            write_post(
                store,
                community,
                topic,
                number,
                &who,
                now,
                reply_to,
                mentions.clone(),
                body,
            );
            let listed = about.flags & topic_flag::UNLISTED == 0;
            if listed {
                unlist(store, community, counters.category, counters.bumped, topic);
                list(store, community, counters.category, now, topic);
            }
            counters.bumped = now;
            counters.replies += 1;
            counters.last_poster = who.member;
            let shown = [counters.p1, counters.p2, counters.p3, counters.p4];
            if !shown.contains(&who.member) {
                match shown.iter().position(|member| *member == 0) {
                    Some(1) => counters.p2 = who.member,
                    Some(2) => counters.p3 = who.member,
                    Some(3) => counters.p4 = who.member,
                    _ => {}
                }
            }
            put(store, &keys::topic_stats(community, topic), &counters);
            if number as u32 >= bound::POSTS {
                about.flags |= topic_flag::CLOSED;
                put(store, &keys::topic(community, topic), &about);
            }
            stats.posts += 1;
            stats.last_activity = now;
            let mut mine = member_stats(store, community, who.member);
            mine.posts += 1;
            mine.last_post = now;
            put(store, &keys::member_stats(community, who.member), &mine);
            let told = |kind| Notif {
                kind,
                actor: who.member,
                topic,
                post: number,
                time: now,
            };
            notify(store, community, answered, told(notif::REPLY), &mut out);
            for mentioned in mentions {
                if mentioned != answered {
                    notify(store, community, mentioned, told(notif::MENTION), &mut out);
                }
            }
            out.topic = topic;
            out.post = number;
        }
        Request::EditPost { topic, post, body } => {
            check_body(&body)?;
            let key = keys::post(community, topic, post);
            let mut row: Post = get(store, &key).ok_or("no such post")?;
            if row.author != who.member && !who.staff() {
                return Err("only its author or staff edit a post");
            }
            if row.flags & post_flag::DELETED != 0 {
                return Err("the post was deleted");
            }
            row.flags =
                (row.flags & !post_flag::BROTLI) | if body.brotli { post_flag::BROTLI } else { 0 };
            row.edited = now;
            row.text_len = body.text_len;
            row.body = body.bytes;
            put(store, &key, &row);
            out.topic = topic;
            out.post = post;
        }
        Request::EditTopic {
            topic,
            title,
            category,
        } => {
            if title.is_empty() || title.len() > bound::TITLE {
                return Err("a title is 1 to 200 bytes");
            }
            let key = keys::topic(community, topic);
            let mut about: Topic = get(store, &key).ok_or("no such topic")?;
            if about.author != who.member && !who.staff() {
                return Err("only its author or staff edit a topic");
            }
            if category != about.category {
                let to: Category =
                    get(store, &keys::category(community, category)).ok_or("no such category")?;
                if to.flags & category_flag::STAFF_ONLY != 0 && !who.staff() {
                    return Err("only staff start topics in this category");
                }
                let mut counters: TopicStats =
                    get(store, &keys::topic_stats(community, topic)).ok_or("no such topic")?;
                if about.flags & topic_flag::UNLISTED == 0 {
                    store.remove(&keys::latest(
                        community,
                        about.category,
                        counters.bumped,
                        topic,
                    ));
                    set(
                        store,
                        &keys::latest(community, category, counters.bumped, topic),
                    );
                }
                counters.category = category;
                put(store, &keys::topic_stats(community, topic), &counters);
                for (which, by) in [(about.category, -1i64), (category, 1)] {
                    let mut count: CategoryStats =
                        get(store, &keys::category_stats(community, which)).unwrap_or_default();
                    count.topics = (count.topics as i64 + by).max(0) as u32;
                    put(store, &keys::category_stats(community, which), &count);
                }
                about.category = category;
            }
            about.title = title;
            put(store, &key, &about);
            out.topic = topic;
        }
        Request::DeletePost { topic, post } => {
            if post == 1 {
                return Err("a topic's first post is not deleted: staff unlist the topic");
            }
            let key = keys::post(community, topic, post);
            let mut row: Post = get(store, &key).ok_or("no such post")?;
            if row.author != who.member && !who.staff() {
                return Err("only its author or staff delete a post");
            }
            row.flags = (row.flags | post_flag::DELETED) & !post_flag::BROTLI;
            row.text_len = 0;
            row.body = Vec::new();
            row.mentions = Vec::new();
            put(store, &key, &row);
            out.topic = topic;
            out.post = post;
        }
        Request::Like { topic, post, on } => {
            let key = keys::like(community, topic, post, who.member);
            let stats_key = keys::post_stats(community, topic, post);
            let mut liked: PostStats = get(store, &stats_key).ok_or("no such post")?;
            if liked.author == who.member {
                return Err("a post is not liked by its author");
            }
            // A like that is already there, or an unlike of none: nothing changes.
            if has(store, &key) == on {
                return Ok(out);
            }
            let by: i64 = if on { 1 } else { -1 };
            let add = |count: u32| (count as i64 + by).max(0) as u32;
            if on {
                set(store, &key);
            } else {
                store.remove(&key);
            }
            liked.likes = add(liked.likes);
            put(store, &stats_key, &liked);
            let mut counters: TopicStats =
                get(store, &keys::topic_stats(community, topic)).ok_or("no such topic")?;
            counters.likes = add(counters.likes);
            put(store, &keys::topic_stats(community, topic), &counters);
            let mut theirs = member_stats(store, community, liked.author);
            theirs.likes_received = add(theirs.likes_received);
            put(store, &keys::member_stats(community, liked.author), &theirs);
            if on && LIKES_TOLD.contains(&liked.likes) {
                notify(
                    store,
                    community,
                    liked.author,
                    Notif {
                        kind: notif::LIKE,
                        actor: who.member,
                        topic,
                        post,
                        time: now,
                    },
                    &mut out,
                );
            }
            out.topic = topic;
            out.post = post;
        }
        Request::Flag {
            topic,
            post,
            reason,
        } => {
            let counters: TopicStats =
                get(store, &keys::topic_stats(community, topic)).ok_or("no such topic")?;
            if !post_exists(&counters, post) {
                return Err("no such post");
            }
            put(
                store,
                &keys::flag(community, topic, post, who.member),
                &Flag { reason, time: now },
            );
        }
        Request::SetTopicFlags { topic, flags } => {
            let key = keys::topic(community, topic);
            let mut about: Topic = get(store, &key).ok_or("no such topic")?;
            let flags = flags & topic_flag::ALL;
            let turned = |bit: u8| (about.flags & bit != 0, flags & bit != 0);
            match turned(topic_flag::PINNED) {
                (false, true) => {
                    let prefix = keys::of_community(keys::table::TOPIC, 1, community);
                    let slice = crate::store::Slice {
                        limit: bound::PINNED,
                        ..Default::default()
                    };
                    if crate::store::page(store, &prefix, &slice).rows.len() >= bound::PINNED {
                        return Err("at most 8 topics are pinned");
                    }
                    set(store, &keys::pinned(community, topic));
                }
                (true, false) => store.remove(&keys::pinned(community, topic)),
                _ => {}
            }
            let counters: TopicStats =
                get(store, &keys::topic_stats(community, topic)).ok_or("no such topic")?;
            match turned(topic_flag::UNLISTED) {
                (false, true) => {
                    unlist(store, community, counters.category, counters.bumped, topic)
                }
                (true, false) => list(store, community, counters.category, counters.bumped, topic),
                _ => {}
            }
            about.flags = flags;
            put(store, &key, &about);
            log(
                store,
                community,
                stats.seq,
                ModLog {
                    kind: modlog::TOPIC_FLAGS,
                    actor: who.member,
                    target: about.author,
                    topic,
                    post: flags as u16,
                    time: now,
                },
            );
            out.topic = topic;
        }
        Request::HidePost {
            topic,
            post,
            hidden,
        } => {
            let key = keys::post(community, topic, post);
            let mut row: Post = get(store, &key).ok_or("no such post")?;
            row.flags = if hidden {
                row.flags | post_flag::HIDDEN
            } else {
                row.flags & !post_flag::HIDDEN
            };
            put(store, &key, &row);
            clear_flags(store, community, topic, post);
            let kind = if hidden {
                modlog::HID_POST
            } else {
                modlog::UNHID_POST
            };
            log(
                store,
                community,
                stats.seq,
                ModLog {
                    kind,
                    actor: who.member,
                    target: row.author,
                    topic,
                    post,
                    time: now,
                },
            );
            if hidden {
                notify(
                    store,
                    community,
                    row.author,
                    Notif {
                        kind: notif::MODERATED,
                        actor: who.member,
                        topic,
                        post,
                        time: now,
                    },
                    &mut out,
                );
            }
            out.topic = topic;
            out.post = post;
        }
        Request::ResolveFlags { topic, post } => {
            clear_flags(store, community, topic, post);
            log(
                store,
                community,
                stats.seq,
                ModLog {
                    kind: modlog::RESOLVED_FLAGS,
                    actor: who.member,
                    target: 0,
                    topic,
                    post,
                    time: now,
                },
            );
        }
    }
    put(store, &keys::stats(community), &stats);
    Ok(out)
}
