//! ChainMail on chain.
//!
//! A message is sealed by its sender's device and opened by its readers'
//! devices; the chain never sees one. It keeps:
//!
//! - A POINTER for each reader: `{ reader, id }` (the inbox row) to the
//!   message's head `{ from, provider, content id, size, sent, expires }`.
//!   `provider` is the sender's preferred provider, where the body is
//!   kept; `cid` is the SHA-256 of the sealed body.
//! - THE BODY, once, until the last reader has taken its copy (`take`) or
//!   the sender's self-destruct date has passed, whichever is first. Only a
//!   reader or the sender is answered it (`r-mail`).
//!   (PLATFORM GAP: there is no provider-side store that serves bytes to an
//!   authenticated account only and bills the sender; Files serves
//!   everything to anyone. Until there is one the body is this row and the
//!   network is the one provider. The pointer already says where.)
//! - A KNOCK: "`from` wants to write to `to`", with no content at all, for
//!   an account that has published no key roots and so cannot be sealed
//!   to. One per pair of accounts; it goes when it is answered, taken back
//!   or 30 days old.
//!
//! EXPIRY. Every message has a self-destruct date set by its sender (`ttl`
//! from the block's time). Nothing runs by itself on a chain, so an expired
//! message is in the tables until an action removes it; it is not readable
//! in the meantime (the queries refuse by the block's time). EVERY `send`
//! FIRST REMOVES UP TO 2 EXPIRED MESSAGES, the one that expired first
//! first, whoever sent them. `sweep` does the same for anybody.
//!
//! WHO IS CREDITED. The network credits freed storage to the account whose
//! transaction removes the rows (up to what that account has itself paid
//! for; the rest is shared by everybody): the sender whose `send` clears,
//! the reader whose `take` removes the last pointer, whoever sweeps. It is
//! never sent back to the account that stored the message.
//!
//! EVERY INPUT IS BOUNDED ([`limits`]) before anything else is done, and
//! no action walks more rows than a stated bound: `send` asks Accounts
//! about at most 32 names, removes at most 2 expired messages (each at
//! most 34 rows) and writes at most 35 rows; `take` touches at most 64
//! messages; `sweep` at most 32.

pub mod limits {
    /// The readers of one message.
    pub const MAX_RECIPIENTS: usize = 32;
    /// The most bytes of a sealed body.
    pub const MAX_BODY: usize = 64 * 1024;
    /// A message is kept an hour at least, a year at most, 30 days if the sender does not say.
    pub const MIN_TTL: u32 = 60 * 60;
    pub const MAX_TTL: u32 = 365 * 24 * 60 * 60;
    pub const DEFAULT_TTL: u32 = 30 * 24 * 60 * 60;
    /// The expired messages one `send` removes first.
    pub const CLEAR_PER_SEND: u32 = 2;
    pub const MAX_TAKE: usize = 64;
    pub const MAX_SWEEP: u8 = 32;
    /// The most bytes of a provider's origin (as Profiles has it).
    pub const MAX_PROVIDER: usize = 128;
    /// A content id: SHA-256.
    pub const CID_LEN: usize = 32;
    /// For how long a knock is kept.
    pub const KNOCK_TTL: u32 = 30 * 24 * 60 * 60;
    /// The knocks one `answer` or `sweepKnocks` removes.
    pub const MAX_KNOCKS: usize = 32;
}

/// Whether what expires at `expires` is gone at `now`: to the queries, and for the actions that clear.
pub fn expired(expires: u32, now: u32) -> bool {
    expires <= now
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// The id of the last message stored: one row.
    #[table(name = "CounterTable", index = 0)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Counter {
        pub last: u64,
    }
    impl Counter {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A message, without its body. `to`: the readers that have not taken
    /// it yet, at most 32; the message is removed with the last.
    #[table(name = "MailTable", index = 1)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct MailHead {
        pub id: u64,
        pub from: AccountNumber,
        /// The time of the block that stored it, in seconds.
        pub sent: u32,
        /// The sender's self-destruct date: from then on it is gone to every query, and may be removed.
        pub expires: u32,
        /// The bytes of its body.
        pub size: u32,
        /// Where the body is kept: the origin of the sender's provider; empty: the network.
        pub provider: String,
        /// The SHA-256 of the body.
        pub cid: Vec<u8>,
        pub to: Vec<AccountNumber>,
    }
    impl MailHead {
        #[primary_key]
        fn pk(&self) -> u64 {
            self.id
        }

        /// The order messages expire in.
        #[secondary_key(1)]
        fn by_expiry(&self) -> (u32, u64) {
            (self.expires, self.id)
        }
    }

    /// A message's sealed body: opaque to the chain.
    #[table(name = "BodyTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct MailBody {
        #[primary_key]
        pub id: u64,
        pub body: Vec<u8>,
    }

    /// A reader's pointer: a fact that is its key.
    #[table(name = "InboxTable", index = 3)]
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

    /// `from` wants to write to `to`, which could not be sealed to. No content.
    #[table(name = "KnockTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Knock {
        pub to: AccountNumber,
        pub from: AccountNumber,
        /// The time of the block that stored it, in seconds.
        pub at: u32,
    }
    impl Knock {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.to, self.from)
        }

        /// The knocks an account sent.
        #[secondary_key(1)]
        fn by_sender(&self) -> (AccountNumber, AccountNumber) {
            (self.from, self.to)
        }
    }
}

#[psibase::service(name = "mail", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::limits::*;
    use crate::tables::*;
    use psibase::services::accounts::Wrapper as Accounts;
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

    fn stored<E>(result: Result<(), E>) {
        if result.is_err() {
            abort_message("a row could not be stored");
        }
    }

    fn distinct(accounts: &[AccountNumber]) -> bool {
        accounts.iter().enumerate().all(|(at, account)| !accounts[..at].contains(account))
    }

    /// Removes up to `most` messages whose date has passed, the one that
    /// expired first first: head, body and what pointers are left.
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

    /// Stores a sealed message for `to` (1 to 32 accounts that exist, each
    /// once) until `ttl` seconds from now (an hour to a year; 0: 30 days),
    /// the sender's self-destruct date. `body`: 1 to 65,536 bytes, opaque;
    /// `cid`: its SHA-256; `provider`: where the sender keeps it (the
    /// origin of its preferred provider, at most 128 bytes; empty: the
    /// network). Up to 2 expired messages are removed first. Returns the
    /// message's id.
    #[action]
    fn send(to: Vec<AccountNumber>, provider: String, cid: Vec<u8>, ttl: u32, body: Vec<u8>) -> u64 {
        if to.is_empty() || to.len() > MAX_RECIPIENTS {
            abort_message("a message has 1 to 32 readers");
        }
        if body.is_empty() || body.len() > MAX_BODY {
            abort_message("a body is 1 to 65536 bytes");
        }
        if provider.len() > MAX_PROVIDER || provider.bytes().any(|b| b <= b' ' || b > b'~') {
            abort_message("a provider is an origin of at most 128 bytes");
        }
        let ttl = if ttl == 0 { DEFAULT_TTL } else { ttl };
        if !(MIN_TTL..=MAX_TTL).contains(&ttl) {
            abort_message("a message is kept an hour to a year");
        }
        if !distinct(&to) {
            abort_message("a reader is named once");
        }
        if cid.len() != CID_LEN || cid[..] != sha256(&body)[..] {
            abort_message("the content id is not the body's");
        }
        for account in &to {
            if !Accounts::call().exists(*account) {
                abort_message("a reader is no account");
            }
        }
        let from = get_sender();
        let now = now();
        clear_expired(now, CLEAR_PER_SEND);

        let counter = CounterTable::new();
        let id = counter.get_index_pk().get(&()).map_or(0, |row| row.last) + 1;
        stored(counter.put(&Counter { last: id }));

        let inboxes = InboxTable::new();
        for account in &to {
            stored(inboxes.put(&Inbox { to: *account, id }));
        }
        stored(MailTable::new().put(&MailHead { id, from, sent: now, expires: now + ttl, size: body.len() as u32, provider, cid, to }));
        stored(BodyTable::new().put(&MailBody { id, body }));
        id
    }

    /// The reader's device has its copy of these (1 to 64) messages
    /// addressed to it: its pointers are removed, and a message whose last
    /// pointer goes is removed with its body.
    #[action]
    fn take(ids: Vec<u64>) {
        if ids.is_empty() || ids.len() > MAX_TAKE {
            abort_message("1 to 64 messages are taken at a time");
        }
        let account = get_sender();
        let mails = MailTable::new();
        let inboxes = InboxTable::new();
        for id in &ids {
            let Some(mut head) = mails.get_index_pk().get(id) else { abort_message("no such message") };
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
    }

    /// The sender takes back a message of its own before its date: it is removed whole.
    #[action]
    fn recall(id: u64) {
        let mails = MailTable::new();
        let Some(head) = mails.get_index_pk().get(&id) else { abort_message("no such message") };
        if head.from != get_sender() {
            abort_message("not your message");
        }
        let inboxes = InboxTable::new();
        for to in &head.to {
            inboxes.erase(&(*to, id));
        }
        BodyTable::new().erase(&id);
        mails.remove(&head);
    }

    /// Removes up to `n` (1 to 32) messages whose date has passed, the one
    /// that expired first first. Anybody.
    #[action]
    fn sweep(n: u8) {
        if n == 0 || n > MAX_SWEEP {
            abort_message("1 to 32 messages are swept at a time");
        }
        clear_expired(now(), n as u32);
    }

    /// "I want to write to you", to an account that exists: one row with no
    /// content. Knocking again while one stands is nothing new.
    #[action]
    fn knock(to: AccountNumber) {
        let from = get_sender();
        if to == from {
            abort_message("nobody knocks at their own door");
        }
        if !Accounts::call().exists(to) {
            abort_message("no such account");
        }
        let knocks = KnockTable::new();
        if knocks.get_index_pk().get(&(to, from)).is_none() {
            stored(knocks.put(&Knock { to, from, at: now() }));
        }
    }

    /// The knocked-at account has seen these knocks (1 to 32 senders): they are removed.
    #[action]
    fn answer(from: Vec<AccountNumber>) {
        if from.is_empty() || from.len() > MAX_KNOCKS {
            abort_message("1 to 32 knocks are answered at a time");
        }
        let to = get_sender();
        let knocks = KnockTable::new();
        for account in &from {
            knocks.erase(&(to, *account));
        }
    }

    /// The knocker takes its knock back.
    #[action]
    fn unknock(to: AccountNumber) {
        KnockTable::new().erase(&(to, get_sender()));
    }

    /// Removes these knocks (1 to 32, each `(to, from)`) that are 30 days old. Anybody.
    #[action]
    fn sweepKnocks(knocks: Vec<(AccountNumber, AccountNumber)>) {
        if knocks.is_empty() || knocks.len() > MAX_KNOCKS {
            abort_message("1 to 32 knocks are swept at a time");
        }
        let now = now();
        let table = KnockTable::new();
        for key in &knocks {
            if let Some(row) = table.get_index_pk().get(key) {
                if crate::expired(row.at + KNOCK_TTL, now) {
                    table.remove(&row);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
