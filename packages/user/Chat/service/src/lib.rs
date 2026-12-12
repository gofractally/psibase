//! Chat on chain.
//!
//! Messages are sealed by their sender's client and opened by their
//! readers' clients; the chain never sees a message. It keeps three things:
//!
//! - THE KEY DIRECTORY: each account's public chat keys (one to seal to, one
//!   to check signatures with). The transaction that sets them is signed by
//!   the account, and that is the chain's word that the keys are its own.
//!   Public.
//! - MAIL: a sealed, opaque body for recipients who may be away, kept until
//!   every recipient has acknowledged it or its time has run out, whichever
//!   is first. Only a recipient can acknowledge; nobody can read another's.
//! - nothing of a SIGNAL: it is emitted as a live event to its readers and
//!   stored nowhere.
//!
//! STORAGE. A mail is a small head (who, when, the recipients who have not
//! acknowledged yet), its body in a row of its own (so that an
//! acknowledgement rewrites the head only), one inbox row for each
//! recipient who has not acknowledged, and its place in the order of
//! expiry (the head's second key). Whoever removes rows is credited the
//! storage they free: a recipient who acknowledges the last copy, a sender
//! whose `send` clears expired mail first, anybody who calls `sweep`.
//!
//! EXPIRY. Nothing runs by itself on a chain, so an expired mail is in the
//! tables until an action removes it. It is not readable in the meantime:
//! the queries refuse a row whose time has passed (`r-chat`).
//!
//! EVERY INPUT IS BOUNDED (`limits`), and each bound is checked before the
//! action does anything else. No action walks more rows than a stated
//! bound: `send` reads at most 33 key rows, removes at most 2 expired mails
//! (each at most 34 rows) and writes at most 35 rows; `ack` touches at most
//! 64 mails; `sweep` at most 32.

pub use chat_wire as wire;
pub use chat_wire::{events, limits};

/// Whether a mail that expires at `expires` is gone at `now`: to the
/// queries, and for the actions that clear.
pub fn expired(expires: u32, now: u32) -> bool {
    expires <= now
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// An account's public chat keys. Public.
    #[table(name = "KeysTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Keys {
        #[primary_key]
        pub account: AccountNumber,
        /// 1 for the first keys, one more with every change.
        pub version: u32,
        /// The key others seal to: 33 bytes, a compressed P-256 point.
        pub enc_key: Vec<u8>,
        /// The key others check this account's signatures with: the same form.
        pub sign_key: Vec<u8>,
        /// The time of the block that set them, in seconds.
        pub set_at: u32,
    }

    /// The id of the last mail stored: one row.
    #[table(name = "CounterTable", index = 1)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Counter {
        pub last: u64,
    }
    impl Counter {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A mail, without its body. `to`: the recipients that have not
    /// acknowledged it yet, at most 32; the mail is removed with the last.
    #[table(name = "MailTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct MailHead {
        pub id: u64,
        pub from: AccountNumber,
        /// The time of the block that stored it, in seconds.
        pub sent: u32,
        /// From this time on it is gone to every query, and may be removed.
        pub expires: u32,
        /// The bytes of its body.
        pub size: u32,
        pub to: Vec<AccountNumber>,
    }
    impl MailHead {
        #[primary_key]
        fn pk(&self) -> u64 {
            self.id
        }

        /// The order mails expire in.
        #[secondary_key(1)]
        fn by_expiry(&self) -> (u32, u64) {
            (self.expires, self.id)
        }
    }

    /// A mail's sealed body: opaque to the chain.
    #[table(name = "BodyTable", index = 3)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct MailBody {
        #[primary_key]
        pub id: u64,
        pub body: Vec<u8>,
    }

    /// An account's unacknowledged mail, by id: a fact that is its key.
    #[table(name = "InboxTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Inbox {
        pub to: AccountNumber,
        pub id: u64,
    }
    impl Inbox {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64) {
            (self.to, self.id)
        }
    }
}

#[psibase::service(name = "chat", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use chat_wire::events::{self, Event};
    use chat_wire::limits::*;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    /// The block's time, in seconds. One field of the header, read where it lies.
    fn now() -> u32 {
        let action = psio::to_pssz(&Transact::pack_from(get_service()).currentBlock());
        let header = get_result_bytes(call_or_abort(&action, 0));
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }

    /// A live event: streamed to the pages that may read it, stored nowhere.
    fn emit(event: &Event, to: &[AccountNumber]) {
        let mut readers = [0u64; MAX_SIGNAL_READERS];
        let count = to.len().min(readers.len());
        for (reader, account) in readers.iter_mut().zip(to) {
            *reader = account.value;
        }
        if let Some(packed) = event.pack(&readers[..count]) {
            unsafe { native_raw::emitEvent(0, packed.as_ptr(), packed.len() as u32) }
        }
    }

    fn stored<E>(result: Result<(), E>) {
        if result.is_err() {
            abort_message("a row could not be stored");
        }
    }

    fn a_key(key: &[u8]) -> bool {
        key.len() == KEY_LEN && (key[0] == 2 || key[0] == 3)
    }

    fn distinct(accounts: &[AccountNumber]) -> bool {
        accounts.iter().enumerate().all(|(at, account)| !accounts[..at].contains(account))
    }

    fn has_keys(keys: &KeysTable, account: AccountNumber) -> bool {
        keys.get_index_pk().get(&account).is_some()
    }

    /// Removes up to `most` mails whose time has run out at `now`, the one
    /// that expired first first: head, body, and the inbox rows of the
    /// recipients who never acknowledged. How many it removed.
    fn clear_expired(now: u32, most: u32) -> u32 {
        let mails = MailTable::new();
        let bodies = BodyTable::new();
        let inboxes = InboxTable::new();
        let mut cleared = 0;
        while cleared < most {
            let first = mails.get_index::<(u32, u64)>(1).range(..=(now, u64::MAX)).next();
            let Some(head) = first else { break };
            for to in &head.to {
                inboxes.erase(&(*to, head.id));
            }
            bodies.erase(&head.id);
            mails.remove(&head);
            cleared += 1;
        }
        cleared
    }

    /// Sets the sender's chat keys. `expectVersion`: the version of the
    /// keys it has now, 0 for none; the new keys have the next. Each key is
    /// 33 bytes, a compressed P-256 point (first byte 2 or 3); whether it
    /// is on the curve is for whoever uses it to check.
    #[action]
    fn setKeys(expectVersion: u32, encKey: Vec<u8>, signKey: Vec<u8>) {
        if !a_key(&encKey) || !a_key(&signKey) {
            abort_message("a key is 33 bytes, the first 2 or 3");
        }
        let account = get_sender();
        let keys = KeysTable::new();
        let version = keys.get_index_pk().get(&account).map_or(0, |row| row.version);
        if version != expectVersion {
            abort_message("the keys are not at the version expected");
        }
        let Some(version) = version.checked_add(1) else { abort_message("no more versions") };
        let row = Keys { account, version, enc_key: encKey, sign_key: signKey, set_at: now() };
        stored(keys.put(&row));
        let event = events::KeysChanged { account: account.value, version, enc_key: row.enc_key, sign_key: row.sign_key };
        emit(&Event::KeysChanged(event), &[]);
    }

    /// Stores a sealed mail for `to` (1 to 32 accounts, each once, each
    /// with chat keys; the sender may be one of them), to be kept for `ttl`
    /// seconds (0: 30 days; otherwise a minute to 30 days). Its id. Before
    /// it stores anything it removes up to 2 mails whose time has run out.
    #[action]
    fn send(to: Vec<AccountNumber>, ttl: u32, body: Vec<u8>) -> u64 {
        if to.is_empty() || to.len() > MAX_RECIPIENTS {
            abort_message("a mail has 1 to 32 recipients");
        }
        if body.is_empty() || body.len() > MAX_BODY {
            abort_message("a body is 1 to 16384 bytes");
        }
        let ttl = if ttl == 0 { DEFAULT_TTL } else { ttl };
        if !(MIN_TTL..=MAX_TTL).contains(&ttl) {
            abort_message("a mail is kept a minute to 30 days");
        }
        if !distinct(&to) {
            abort_message("a recipient is named once");
        }
        let from = get_sender();
        let keys = KeysTable::new();
        if !has_keys(&keys, from) {
            abort_message("sender has no chat key");
        }
        for account in &to {
            if !has_keys(&keys, *account) {
                abort_message("recipient has no chat key");
            }
        }

        let now = now();
        clear_expired(now, CLEAR_PER_SEND);

        let counter = CounterTable::new();
        let id = counter.get_index_pk().get(&()).map_or(0, |row| row.last) + 1;
        stored(counter.put(&Counter { last: id }));

        let size = body.len() as u32;
        let expires = now + ttl;
        let inboxes = InboxTable::new();
        for account in &to {
            stored(inboxes.put(&Inbox { to: *account, id }));
        }
        let head = MailHead { id, from, sent: now, expires, size, to };
        stored(MailTable::new().put(&head));
        let row = MailBody { id, body };
        stored(BodyTable::new().put(&row));

        let inline = if row.body.len() <= EVENT_INLINE_BODY { row.body } else { Vec::new() };
        let event = events::Mail { id, from: from.value, sent: now, expires, size, body: inline };
        emit(&Event::Mail(event), &head.to);
        id
    }

    /// The sender has these mails (1 to 64 ids) and needs them kept no
    /// longer. Each must be addressed to the sender and not acknowledged by
    /// it before; a mail is removed when its last recipient acknowledges.
    #[action]
    fn ack(ids: Vec<u64>) {
        if ids.is_empty() || ids.len() > MAX_ACK {
            abort_message("1 to 64 mails are acknowledged at a time");
        }
        let account = get_sender();
        let mails = MailTable::new();
        let inboxes = InboxTable::new();
        for id in &ids {
            let Some(mut head) = mails.get_index_pk().get(id) else { abort_message("no such mail") };
            let Some(at) = head.to.iter().position(|to| *to == account) else { abort_message("not addressed to you") };
            inboxes.erase(&(account, *id));
            if head.to.len() == 1 {
                BodyTable::new().erase(id);
                mails.remove(&head);
            } else {
                head.to.remove(at);
                stored(mails.put(&head));
            }
        }
        emit(&Event::Acked(events::Acked { account: account.value, ids }), &[]);
    }

    /// Removes up to `n` (1 to 32) mails whose time has run out, the one
    /// that expired first first. Anybody.
    #[action]
    fn sweep(n: u8) {
        if n == 0 || n > MAX_SWEEP {
            abort_message("1 to 32 mails are swept at a time");
        }
        clear_expired(now(), n as u32);
    }

    /// Sends `data` (1 to 1900 bytes, sealed by the sender's client) to the
    /// connected pages of `to` (1 to 64 accounts, each once). Nothing is
    /// stored: a reader that is away never learns of it.
    #[action]
    fn signal(to: Vec<AccountNumber>, data: Vec<u8>) {
        if to.is_empty() || to.len() > MAX_SIGNAL_READERS {
            abort_message("a signal has 1 to 64 readers");
        }
        if data.is_empty() || data.len() > MAX_SIGNAL {
            abort_message("a signal is 1 to 1900 bytes");
        }
        if !distinct(&to) {
            abort_message("a reader is named once");
        }
        let from = get_sender();
        if !has_keys(&KeysTable::new(), from) {
            abort_message("sender has no chat key");
        }
        emit(&Event::Signal(events::Signal { from: from.value, data }), &to);
    }
}

#[cfg(test)]
mod tests;
