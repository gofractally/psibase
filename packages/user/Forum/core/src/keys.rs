//! The keys, in psio's key form. Every key starts with the table and the
//! index within it; what the node puts in front (the service) is the
//! store's business. `!x` in a key is the complement of `x`, so that the
//! largest sorts first.

use crate::rows::Account;
use psio::key::KeyPack;

pub mod table {
    pub const CONFIG: u16 = 0;
    pub const COMMUNITY: u16 = 1;
    pub const MEMBER: u16 = 2;
    pub const INVITE_LINK: u16 = 3;
    // The index's tables. Under index threads these are the index
    // service's own, in its own database.
    pub const META: u16 = 16;
    pub const STATS: u16 = 17;
    pub const CATEGORY: u16 = 18;
    pub const CATEGORY_STATS: u16 = 19;
    pub const MEMBER_DIR: u16 = 20;
    pub const MEMBER_STATS: u16 = 21;
    pub const NOTIF: u16 = 22;
    pub const TOPIC: u16 = 23;
    pub const TOPIC_STATS: u16 = 24;
    pub const POST: u16 = 25;
    pub const POST_STATS: u16 = 26;
    pub const LIKE: u16 = 27;
    pub const BY_AUTHOR: u16 = 28;
    pub const FLAG: u16 = 29;
    pub const MOD_LOG: u16 = 30;
}
use table::*;

/// The key of `rest` in index `index` of `table`. With `()`, the prefix of
/// the whole index.
pub fn key<K: KeyPack>(table: u16, index: u8, rest: &K) -> Vec<u8> {
    let mut out = psio::to_key(&(table, index));
    psio::key::to_key_into(rest, &mut out).expect("a key of fixed-size fields");
    out
}

pub fn config() -> Vec<u8> {
    key(CONFIG, 0, &())
}
pub fn community(id: u32) -> Vec<u8> {
    key(COMMUNITY, 0, &id)
}
pub fn by_slug(slug: &str) -> Vec<u8> {
    key(COMMUNITY, 1, &slug.to_string())
}
pub fn member(account: Account, community: u32) -> Vec<u8> {
    key(MEMBER, 0, &(account, community))
}
/// An account's memberships and invitations.
pub fn members_of(account: Account) -> Vec<u8> {
    key(MEMBER, 0, &account)
}
pub fn invite_link(community: u32, secret_hash: u128) -> Vec<u8> {
    key(INVITE_LINK, 0, &(community, secret_hash))
}

pub fn meta(community: u32) -> Vec<u8> {
    key(META, 0, &community)
}
pub fn stats(community: u32) -> Vec<u8> {
    key(STATS, 0, &community)
}
pub fn by_size(members: u32, community: u32) -> Vec<u8> {
    key(STATS, 1, &(!members, community))
}
pub fn by_size_all() -> Vec<u8> {
    key(STATS, 1, &())
}
pub fn category(community: u32, category: u8) -> Vec<u8> {
    key(CATEGORY, 0, &(community, category))
}
pub fn category_stats(community: u32, category: u8) -> Vec<u8> {
    key(CATEGORY_STATS, 0, &(community, category))
}
pub fn member_dir(community: u32, member: u32) -> Vec<u8> {
    key(MEMBER_DIR, 0, &(community, member))
}
pub fn staff(community: u32, member: u32) -> Vec<u8> {
    key(MEMBER_DIR, 1, &(community, member))
}
pub fn member_stats(community: u32, member: u32) -> Vec<u8> {
    key(MEMBER_STATS, 0, &(community, member))
}
pub fn notif(community: u32, member: u32, seq: u32) -> Vec<u8> {
    key(NOTIF, 0, &(community, member, seq))
}
pub fn notifs_of(community: u32, member: u32) -> Vec<u8> {
    key(NOTIF, 0, &(community, member))
}
pub fn topic(community: u32, topic: u32) -> Vec<u8> {
    key(TOPIC, 0, &(community, topic))
}
pub fn pinned(community: u32, topic: u32) -> Vec<u8> {
    key(TOPIC, 1, &(community, topic))
}
pub fn topic_stats(community: u32, topic: u32) -> Vec<u8> {
    key(TOPIC_STATS, 0, &(community, topic))
}
pub fn latest(community: u32, category: u8, bumped: u32, topic: u32) -> Vec<u8> {
    key(TOPIC_STATS, 1, &(community, category, !bumped, topic))
}
/// Secondary key "latest of all": (community, !bumped, topic), for a listed topic.
pub fn latest_all(community: u32, bumped: u32, topic: u32) -> Vec<u8> {
    key(TOPIC_STATS, 2, &(community, !bumped, topic))
}
pub fn latest_of(community: u32) -> Vec<u8> {
    key(TOPIC_STATS, 2, &community)
}
pub fn latest_in(community: u32, category: u8) -> Vec<u8> {
    key(TOPIC_STATS, 1, &(community, category))
}
pub fn post(community: u32, topic: u32, post: u16) -> Vec<u8> {
    key(POST, 0, &(community, topic, post))
}
pub fn posts_of(community: u32, topic: u32) -> Vec<u8> {
    key(POST, 0, &(community, topic))
}
pub fn post_stats(community: u32, topic: u32, post: u16) -> Vec<u8> {
    key(POST_STATS, 0, &(community, topic, post))
}
pub fn like(community: u32, topic: u32, post: u16, member: u32) -> Vec<u8> {
    key(LIKE, 0, &(community, topic, post, member))
}
pub fn likes_of(community: u32, topic: u32, post: u16) -> Vec<u8> {
    key(LIKE, 0, &(community, topic, post))
}
pub fn by_author(community: u32, member: u32, time: u32, topic: u32, post: u16) -> Vec<u8> {
    key(BY_AUTHOR, 0, &(community, member, !time, topic, post))
}
pub fn posts_by(community: u32, member: u32) -> Vec<u8> {
    key(BY_AUTHOR, 0, &(community, member))
}
pub fn flag(community: u32, topic: u32, post: u16, reporter: u32) -> Vec<u8> {
    key(FLAG, 0, &(community, topic, post, reporter))
}
pub fn flags_of(community: u32, topic: u32, post: u16) -> Vec<u8> {
    key(FLAG, 0, &(community, topic, post))
}
pub fn mod_log(community: u32, seq: u32) -> Vec<u8> {
    key(MOD_LOG, 0, &(community, seq))
}
/// Every row of one community in a table whose key starts with it.
pub fn of_community(table: u16, index: u8, community: u32) -> Vec<u8> {
    key(table, index, &community)
}

/// What follows `prefix` in `key`, read as `K`.
pub fn rest<K: psio::key::KeyUnpack>(key: &[u8], prefix: &[u8]) -> Option<K> {
    psio::from_key::<K>(key.get(prefix.len()..)?).ok()
}
