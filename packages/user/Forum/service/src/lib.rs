//! Forum on chain.
//!
//! The rules are `forum_core`'s; this is the shell that gives them the
//! node's database and the block's time, and emits the live events they
//! report. An action reads the community's row and one 10-byte row for
//! each account it must check. Posting, replying, editing and liking write
//! nothing to the chain thread's tables (`forum_core::chain`).
//!
//! THE INDEX RUNS INLINE. Index requests and index threads are not on head
//! (SPEC.md, Dependencies), so `forum_core::index` is called here, in the
//! action, and its rows are in this service's database under tables 16 and
//! up. The two halves keep apart all the same: the chain thread's code
//! never reads an index table and the index never reads the chain
//! thread's, so the index moves to its own thread without a row changing.

pub use forum_core as core;

use forum_core::store::{Read, Store};
use psibase::native::{kv_first, kv_get_bytes, kv_last, kv_put_bytes, kv_remove_bytes, KvRow};
use psibase::{DbId, KvHandle, KvMode};

/// The service's rows: `forum_core`'s keys behind the service's account.
pub struct Db {
    handle: KvHandle,
    prefix: Vec<u8>,
}

impl Db {
    pub fn open(mode: KvMode) -> Db {
        let prefix = psio::to_key(&SERVICE);
        Db {
            handle: KvHandle::new(DbId::Service, &prefix, mode),
            prefix,
        }
    }

    fn full(&self, key: &[u8]) -> Vec<u8> {
        let mut full = Vec::with_capacity(self.prefix.len() + key.len());
        full.extend_from_slice(&self.prefix);
        full.extend_from_slice(key);
        full
    }

    /// A row a search found, its key as `forum_core` wrote it. The search
    /// gives the key as the handle takes it, which is `full`'s.
    fn found(&self, row: Option<KvRow>) -> Option<KvRow> {
        row.map(|(key, value)| (key[self.prefix.len()..].to_vec(), value))
    }
}

impl Read for Db {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        kv_get_bytes(&self.handle, &self.full(key))
    }
    // The rows that start with `from[..prefix]` at or after `from`: from
    // `from` to the end of that prefix. A prefix with no end (every byte
    // 255) is the empty upper bound, which is none.
    fn next(&self, from: &[u8], prefix: usize) -> Option<(Vec<u8>, Vec<u8>)> {
        let end =
            psio::key::key_prefix_upper_bound(&self.full(&from[..prefix])).unwrap_or_default();
        self.found(kv_first(&self.handle, &self.full(from), &end))
    }
    // The rows that start with `before[..prefix]` before `before`: from the
    // prefix itself, the least key that starts with it, to `before`. The
    // upper bound is never the empty one: it holds the service's account.
    fn prev(&self, before: &[u8], prefix: usize) -> Option<(Vec<u8>, Vec<u8>)> {
        self.found(kv_last(
            &self.handle,
            &self.full(&before[..prefix]),
            &self.full(before),
        ))
    }
}

impl Store for Db {
    fn put(&mut self, key: &[u8], value: &[u8]) {
        kv_put_bytes(&self.handle, &self.full(key), value);
    }
    fn remove(&mut self, key: &[u8]) {
        kv_remove_bytes(&self.handle, &self.full(key))
    }
}

/// The first 16 bytes of the SHA-256 of an invite link's secret.
pub fn secret_hash(secret: &[u8]) -> u128 {
    let hash = psibase::sha256(secret);
    u128::from_be_bytes(hash[..16].try_into().unwrap())
}

#[psibase::service(name = "forum")]
#[allow(non_snake_case)]
pub mod service {
    use crate::Db;
    use forum_core::chain::Act;
    use forum_core::rows::Body;
    use forum_core::Refused;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    /// The block's time, in seconds. One field of the header, read where it lies.
    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }

    /// Runs one action of the rules and emits what it reports.
    fn act<T>(run: impl FnOnce(&mut Act<'_, Db>) -> Result<T, Refused>) -> T {
        let mut db = Db::open(KvMode::ReadWrite);
        let mut action = Act::new(&mut db, get_sender().value, now());
        let done = match run(&mut action) {
            Ok(done) => done,
            Err(why) => abort_message(why),
        };
        for event in &action.events {
            // A live event: streamed to the pages that may read it, stored nowhere.
            if let Some(packed) = event.pack() {
                unsafe { native_raw::emitEvent(0, packed.as_ptr(), packed.len() as u32) }
            }
        }
        done
    }

    fn body(brotli: bool, textLen: u16, bytes: Vec<u8>) -> Body {
        Body {
            brotli,
            text_len: textLen,
            bytes,
        }
    }

    fn hash(bytes: &[u8]) -> u128 {
        match <[u8; 16]>::try_from(bytes) {
            Ok(hash) => u128::from_be_bytes(hash),
            Err(_) => abort_message("a secret's hash is 16 bytes"),
        }
    }

    // ------------------------------------------------------ communities

    /// The sender becomes the community's owner, admin and member 1. Its id.
    #[action]
    fn createCommunity(
        slug: String,
        flags: u8,
        hue: u16,
        glyph: String,
        name: String,
        description: String,
    ) -> u32 {
        act(|a| a.create_community(slug, flags, hue, glyph, name, description))
    }

    /// 1 members only, 2 invite only, 4 members may invite. Admins.
    #[action]
    fn setPolicy(community: u32, flags: u8) {
        act(|a| a.set_policy(community, flags))
    }

    #[action]
    fn setMeta(community: u32, hue: u16, glyph: String, name: String, description: String) {
        act(|a| a.set_meta(community, hue, glyph, name, description))
    }

    /// Makes or changes one category, 1 to 32. Admins.
    #[action]
    fn setCategory(
        community: u32,
        category: u8,
        hue: u16,
        flags: u8,
        name: String,
        description: String,
    ) {
        act(|a| a.set_category(community, category, hue, flags, name, description))
    }

    /// Refused while the category has topics.
    #[action]
    fn removeCategory(community: u32, category: u8) {
        act(|a| a.remove_category(community, category))
    }

    #[action]
    fn transferOwnership(community: u32, to: AccountNumber) {
        act(|a| a.transfer_ownership(community, to.value))
    }

    // ------------------------------------------------------- membership

    #[action]
    fn join(community: u32) {
        act(|a| a.join(community))
    }

    #[action]
    fn leave(community: u32) {
        act(|a| a.leave(community))
    }

    /// The inviter pays for the row. Good for 7 days.
    #[action]
    fn invite(community: u32, account: AccountNumber) {
        if !services::accounts::Wrapper::call().exists(account) {
            abort_message("no such account");
        }
        act(|a| a.invite(community, account.value))
    }

    #[action]
    fn acceptInvite(community: u32) {
        act(|a| a.accept_invite(community))
    }

    #[action]
    fn declineInvite(community: u32) {
        act(|a| a.decline_invite(community))
    }

    /// `secretHash`: the first 16 bytes of the SHA-256 of the link's secret.
    #[action]
    fn createInviteLink(community: u32, secretHash: Vec<u8>, uses: u16, expires: u32) {
        act(|a| a.create_invite_link(community, hash(&secretHash), uses, expires))
    }

    #[action]
    fn joinWithLink(community: u32, secret: Vec<u8>) {
        if secret.len() > 64 {
            abort_message("a secret is at most 64 bytes");
        }
        act(|a| a.join_with_link(community, crate::secret_hash(&secret)))
    }

    #[action]
    fn revokeInviteLink(community: u32, secretHash: Vec<u8>) {
        act(|a| a.revoke_invite_link(community, hash(&secretHash)))
    }

    // ------------------------------------------------- roles and standing

    /// 0 member, 1 moderator, 2 admin. Admins; not on the owner.
    #[action]
    fn setRole(community: u32, account: AccountNumber, role: u8) {
        act(|a| a.set_role(community, account.value, role))
    }

    /// `until` 0 ends a silence. Staff; not on staff of equal or higher role.
    #[action]
    fn silence(community: u32, account: AccountNumber, until: u32) {
        act(|a| a.silence(community, account.value, until))
    }

    #[action]
    fn ban(community: u32, account: AccountNumber) {
        act(|a| a.ban(community, account.value))
    }

    #[action]
    fn unban(community: u32, account: AccountNumber) {
        act(|a| a.unban(community, account.value))
    }

    // ---------------------------------------------------------- content
    // A body is the text as the sender's client compressed it (Brotli),
    // or plain where that was not smaller: at most 8,192 bytes, decoding
    // to `textLen`, at most 16,384.

    /// The topic's id.
    #[action]
    fn newTopic(
        community: u32,
        category: u8,
        title: String,
        brotli: bool,
        textLen: u16,
        body: Vec<u8>,
    ) -> u32 {
        act(|a| {
            a.new_topic(
                community,
                category,
                title,
                self::body(brotli, textLen, body),
            )
        })
        .topic
    }

    /// The post's number. `replyTo` 0: the topic. A mention of an account
    /// that is not a member is dropped.
    #[action]
    fn reply(
        community: u32,
        topic: u32,
        replyTo: u16,
        mentions: Vec<AccountNumber>,
        brotli: bool,
        textLen: u16,
        body: Vec<u8>,
    ) -> u16 {
        if mentions.len() > forum_core::rows::bound::MENTIONS {
            abort_message("at most 8 mentions");
        }
        let mentions: Vec<u64> = mentions.iter().map(|account| account.value).collect();
        act(|a| {
            a.reply(
                community,
                topic,
                replyTo,
                &mentions,
                self::body(brotli, textLen, body),
            )
        })
        .post
    }

    #[action]
    fn editPost(community: u32, topic: u32, post: u16, brotli: bool, textLen: u16, body: Vec<u8>) {
        act(|a| a.edit_post(community, topic, post, self::body(brotli, textLen, body)));
    }

    #[action]
    fn editTopic(community: u32, topic: u32, title: String, category: u8) {
        act(|a| a.edit_topic(community, topic, title, category));
    }

    #[action]
    fn deletePost(community: u32, topic: u32, post: u16) {
        act(|a| a.delete_post(community, topic, post));
    }

    #[action]
    fn like(community: u32, topic: u32, post: u16, on: bool) {
        act(|a| a.like(community, topic, post, on));
    }

    #[action]
    fn flag(community: u32, topic: u32, post: u16, reason: u8) {
        act(|a| a.flag(community, topic, post, reason));
    }

    /// 1 pinned, 2 closed, 8 unlisted. Staff.
    #[action]
    fn setTopicFlags(community: u32, topic: u32, flags: u8) {
        act(|a| a.set_topic_flags(community, topic, flags));
    }

    #[action]
    fn hidePost(community: u32, topic: u32, post: u16, hidden: bool) {
        act(|a| a.hide_post(community, topic, post, hidden));
    }

    #[action]
    fn resolveFlags(community: u32, topic: u32, post: u16) {
        act(|a| a.resolve_flags(community, topic, post));
    }
}

// The client plugin's query text, compiled from its source, so that a test
// can send exactly what the plugin sends.
#[cfg(test)]
use forum_client_api as api;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../client-plugin/src/answers.rs"]
mod answers;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../client-plugin/src/body.rs"]
mod body;

#[cfg(test)]
mod tests;
