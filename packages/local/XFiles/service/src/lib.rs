//! `x-files`: A HOST'S STORE OF PEOPLE'S FILES (`../../XFILES.md` is the
//! contract; `xfiles_wire` is every record and every signed byte).
//!
//! Node-local: nothing here is chain state. It holds, for each (account,
//! app): the blocks the account stored (opaque bytes by content id; a
//! block's bytes are one plain file in the node's file store, kept once
//! however many accounts store it), the account's latest signed root
//! with this host's counter-signature, and what the account uses.
//!
//! WHO ASKS is proven by the account's signing key IN THE APP (key
//! roots): a session statement naming this host and this domain, in
//! answer to a nonce this node issued. No cookie is read, no login token
//! of the node's, no account-key signature. THE CHAIN IS READ AT THE HEAD
//! BLOCK, by this node, each time (the account's roots, this host's own
//! row): never from a copy, and not at all when the head is older than
//! `MAX_LAG_MS`.
#![allow(non_snake_case)]

use psibase::Checksum256;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// Which account this node is, and how it keeps files. Set by the
    /// node's operator (`POST /config`). NO SECRET IS IN ANY ROW OF THIS SERVICE ON DISK,
    /// and this service's own code holds none: `service::vault`.
    #[table(name = "ConfigTable", index = 0, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        pub account: AccountNumber,
        /// The most bytes one (account, app) may store here.
        pub quota: u64,
        /// The relay this host runs beside the node, if any: its addresses
        /// (`stun:`, `turn:`, `turns:`).
        pub relay_urls: Vec<String>,
        /// THE WINDOW (`wire::live`): how long a block stays here with no
        /// root update adopting it. 0: `wire::live::WINDOW_MS`.
        pub window_ms: u64,
        /// A HOST FOR TESTS: its window may be under an hour, and it says
        /// so to everybody (`feature::TEST_WINDOW`), so that no client
        /// stores anything that matters here.
        pub test_window: bool,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    /// WHAT THIS HOST HAS ON ITS DISK, AND WHAT IT BILLS: the blocks it
    /// keeps a file of (each once, however many accounts keep it) beside
    /// the pins of all accounts (each billed in full). For the node's
    /// owner (`GET /config`). Kept in step with the rows, in their own
    /// transactions; never read to decide anything.
    #[table(name = "DiskTable", index = 15, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Disk {
        pub files: u64,
        pub file_bytes: u64,
        pub pins: u64,
        pub pin_bytes: u64,
    }
    impl Disk {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A BLOCK WHOSE LAST PIN WENT AND WHOSE FILE IS STILL TO GO. Written in
    /// the very write that lets the last pin go, erased when the file and
    /// its row are gone (or the block was pinned again). The request that
    /// let the pin go removes the file when it has answered; if the node
    /// stops before that, the row is what is left to say so, and ANY LATER
    /// REQUEST removes the file (`free_left`). Without it such a file
    /// would stay for ever: nothing else looks for a block with no pin.
    #[table(name = "ToFreeTable", index = 13, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ToFree {
        pub digest: Checksum256,
    }
    impl ToFree {
        #[primary_key]
        fn pk(&self) -> Checksum256 {
            self.digest.clone()
        }
    }

    /// ONLY ON A HOST SET UP FOR TESTS (`test_window`): the request that
    /// lets a block's last pin go does not go on to remove the file, as a
    /// node that stopped at that point. (A setting and not a build: the
    /// chain tests run the one service that is shipped.)
    #[table(name = "TestTable", index = 16, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Test {
        pub stop_before_free: bool,
    }
    impl Test {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A HOST NONCE THAT WAS TAKEN: the statement that carried it made a
    /// session, and no second one will. Written only when a session is
    /// made (so only by an account's own signature), kept until the nonce
    /// would have expired anyway. A nonce that was only GIVEN has no row
    /// anywhere (`xfiles_wire::host_nonce`).
    #[table(name = "UsedTable", index = 1, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Used {
        /// sha256 of the 16 bytes.
        #[primary_key]
        pub id: Checksum256,
        pub exp_ms: u64,
    }
    impl Used {
        #[secondary_key(1)]
        pub fn by_exp(&self) -> (u64, Checksum256) {
            (self.exp_ms, self.id.clone())
        }
    }

    #[table(name = "SessionTable", index = 2, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Session {
        /// sha256 of the token: the token itself is not kept.
        #[primary_key]
        pub id: Checksum256,
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub exp_ms: u64,
        /// When it was opened, by this node's clock.
        pub made_ms: u64,
        /// The version of the account's key roots its statement was checked under. THE SESSION ENDS WHEN THE
        /// ACCOUNT'S ROOTS CHANGE (`bearer`): an account that replaces its keys is rid, at this host, of
        /// whoever held the old ones, at once and not when the session would have run out.
        pub roots: u32,
    }
    impl Session {
        /// An account's sessions in an app, the oldest first.
        #[secondary_key(1)]
        pub fn by_account(&self) -> (AccountNumber, AccountNumber, u64, Checksum256) {
            (self.account, self.app, self.made_ms, self.id.clone())
        }
    }

    /// A block an account keeps here, in an app.
    #[table(name = "PinTable", index = 3, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Pin {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub digest: Checksum256,
        pub codec: u8,
        pub size: u32,
        /// Who may read it (`wire::read`). The list without `readers` is
        /// the owner alone: how a block is stored.
        pub read: u8,
        /// The accounts on its list, beside the owner.
        pub readers: Vec<AccountNumber>,
        /// When this pin was made, by this node's clock: when the account
        /// first stored the block in this app.
        pub stored_ms: u64,
        /// `u64::MAX`: LIVE, a root update adopted it and none released it
        /// since. Otherwise STORED: the node frees it at this time, by its
        /// own clock, unless a root update adopts it or the account stores
        /// it again first (`wire::live`).
        pub due_ms: u64,
        /// How open the pin is to others, kept in step by `kept()` (a key is made of members only): 0, live
        /// and for anybody or anybody signed in; 1, live with a list of readers; 2, the owner's alone or
        /// not adopted yet.
        pub open: u8,
    }
    impl Pin {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber, Checksum256) {
            (self.account, self.app, self.digest.clone())
        }
        /// The row with `open` as its other members make it: EVERY WRITE OF A PIN GOES THROUGH HERE.
        pub fn kept(mut self) -> Self {
            self.open = if !self.is_live() {
                2
            } else if self.read == xfiles_wire::read::PUBLIC
                || self.read == xfiles_wire::read::SIGNED_IN
            {
                0
            } else if !self.readers.is_empty() {
                1
            } else {
                2
            };
            self
        }
        pub fn is_live(&self) -> bool {
            self.due_ms == u64::MAX
        }
        /// As a list answers it: 0 for a live block.
        pub fn free_at_ms(&self) -> u64 {
            if self.is_live() {
                0
            } else {
                self.due_ms
            }
        }
        /// An account's pins in an app, those due first (the live ones last).
        #[secondary_key(1)]
        pub fn by_free(&self) -> (AccountNumber, AccountNumber, u64, Checksum256) {
            (self.account, self.app, self.due_ms, self.digest.clone())
        }
        /// Every account's pins, those due first.
        #[secondary_key(2)]
        pub fn by_due(&self) -> (u64, AccountNumber, AccountNumber, Checksum256) {
            (self.due_ms, self.account, self.app, self.digest.clone())
        }
        /// Who keeps a block: looked at when an account adopts by its id
        /// a block it did not send (`service::readable`).
        /// The pins of a block, THOSE THAT LET SOMEBODY ELSE READ IT FIRST: 0, live and for anybody or anybody
        /// signed in; 1, live with a list of readers; 2, the owner's alone (or not adopted yet). Who asks
        /// whether a block may be pinned by its id looks at the first kinds only, however many hold it alone.
        #[secondary_key(3)]
        pub fn by_digest(&self) -> (Checksum256, u8, AccountNumber, AccountNumber) {
            (self.digest.clone(), self.open, self.account, self.app)
        }
    }

    /// How many pins a stored block has. The file goes with the last, IN
    /// TWO STEPS (`service::retire`): the row is first marked
    /// (`removing_ms`, with no pin left), then the file is removed, then
    /// the row. While it is marked nothing is stored under this digest: a
    /// store that committed its pin before the mark stops the removal, one
    /// that comes after waits. So no pin is ever left without its file.
    #[table(name = "BlockTable", index = 4, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Stored {
        #[primary_key]
        pub digest: Checksum256,
        pub pins: u32,
        pub size: u32,
        /// 0: kept. Otherwise when its removal began.
        pub removing_ms: u64,
    }

    /// What an account keeps and uses here, in an app.
    #[table(name = "UsageTable", index = 5, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Usage {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub bytes: u64,
        pub blocks: u32,
        /// Year * 100 + month (UTC) of the counters below.
        pub period: u32,
        pub bytes_in: u64,
        pub bytes_out: u64,
        pub requests: u64,
        /// Byte-milliseconds stored in `period`, up to `at_ms`.
        pub byte_ms: u128,
        pub at_ms: u64,
        /// Bytes of its PUBLIC files read by anybody else (signed in or not): the owner pays for them.
        pub public_out: u64,
        /// Bytes the host's relay carried for it.
        pub relay_bytes: u64,
        /// THE LIVE SET (`wire::live`): how many of its blocks are live,
        /// and their set value (32 bytes; empty: of no block).
        pub live: u64,
        pub set: Vec<u8>,
    }
    impl Usage {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }

    /// The last root update this node took from an account, in an app:
    /// the packed `xfiles_wire::RootAck` (both signatures). WHAT RECEIPTS
    /// WILL NEED IS ALREADY HERE: the sequence, the chain to the update
    /// before, the account's signature, the host's, the bytes and the time.
    #[table(name = "RootTable", index = 6, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct RootRow {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub sequence: u64,
        pub ack: Vec<u8>,
    }
    impl RootRow {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }

    /// A MONTH THAT IS OVER, for an account in an app: its counters as they
    /// stood at its end and the host's prices when it was closed. Written
    /// once, never changed: a statement for that month is made from this.
    #[table(name = "PeriodTable", index = 7, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Closed {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub period: u32,
        pub bytes: u64,
        pub blocks: u32,
        pub byte_ms: u128,
        pub bytes_in: u64,
        pub bytes_out: u64,
        pub public_out: u64,
        pub relay_bytes: u64,
        pub requests: u64,
        pub storage_price: u64,
        pub net_price: u64,
        pub cpu_price: u64,
        pub block: u32,
        pub closed_ms: u64,
        pub root_sequence: u64,
        pub root_hash: Vec<u8>,
        /// What the host let this account run up when it was closed.
        pub grace: u64,
    }
    impl Closed {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber, u32) {
            (self.account, self.app, self.period)
        }
    }

    /// How many relay credentials an account was given in the hour that
    /// began at `from_ms`, in an app.
    #[table(name = "IceTable", index = 8, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct IceGiven {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub from_ms: u64,
        pub count: u32,
    }
    impl IceGiven {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }

    /// A relay session whose bytes were counted: counted once.
    #[table(name = "RelaySeenTable", index = 9, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct RelaySeen {
        /// sha256 of the relay's own name for the session.
        #[primary_key]
        pub id: Checksum256,
        pub exp_ms: u64,
    }

    /// WHAT THE NODE'S ADMINISTRATOR SET FOR ONE ACCOUNT, in place of the
    /// host's `credit_limit`: a figure of its own, or no limit at all. No
    /// row: the host's `credit_limit`. An account in every app it uses,
    /// and whichever it is: a person, or an app's own account (which pays
    /// for what it lets everyone read).
    #[table(name = "GraceTable", index = 10, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Grace {
        #[primary_key]
        pub account: AccountNumber,
        /// What it may run up before it must have paid (0: nothing).
        pub grace: u64,
        /// Never refused for what it has used; `grace` is then not read.
        pub unlimited: bool,
        pub set_ms: u64,
    }

    /// WHAT AN ACCOUNT'S MONTHS THAT ARE OVER COST, all of them, in every
    /// app: added to when a month is closed, never taken from. What the
    /// account owes is this, plus the months still open, less what the
    /// host has drawn on chain.
    #[table(name = "ChargedTable", index = 11, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Charged {
        #[primary_key]
        pub account: AccountNumber,
        pub closed: u128,
    }

    /// HOW MANY CHALLENGES THIS NODE SIGNED IN THE SECOND `second`, in its
    /// memory only: what bounds the signatures anybody can have it make
    /// (`MAX_CHALLENGES_A_SECOND`).
    #[table(name = "SignedTable", index = 12, db = "Session")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Signed {
        pub second: u64,
        pub count: u32,
    }
    impl Signed {
        #[primary_key]
        fn pk(&self) {}
    }

    /// WHEN THE LAST PERMISSION TAKEN for an account in an app was signed
    /// (`PermitOrder.time_ms`): only a later one is taken, so an old order
    /// played again restores nothing. Kept for as long as the node keeps
    /// anything of the account (a row of 24 bytes).
    #[table(name = "PermitSeenTable", index = 14, db = "Subjective")]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PermitSeen {
        pub account: AccountNumber,
        pub app: AccountNumber,
        pub time_ms: u64,
    }
    impl PermitSeen {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }
}

/// The quota an account has where the node's owner set none: 1 GiB.
pub const DEFAULT_QUOTA: u64 = 1 << 30;
/// The most sessions one account has open in one app at a time (a device
/// each, and some to spare): one more ends the oldest.
pub const MAX_SESSIONS: usize = 16;
/// The most expired rows one request clears away (`UsedTable`).
pub const SWEEP: usize = 8;
/// The most blocks of one account in one app freed in one request because
/// their window passed (`service::touch`).
pub const FREE_AT_ONCE: usize = 256;
/// The most challenges this node signs in one second, for everybody
/// together. A challenge is the one thing a stranger can have the host
/// sign; beyond this it is answered 429 for the price of two reads.
pub const MAX_CHALLENGES_A_SECOND: u32 = 20;
/// A removal that was begun and not finished (the node stopped in
/// between) is finished by whoever next stores that block, after this.
pub const REMOVING_MS: u64 = 30_000;
/// How long a counted relay session is remembered (so that the same
/// report, sent again, is not counted again): 40 days.
pub const RELAY_SEEN_MS: u64 = 40 * 86_400_000;

#[cfg(all(test, target_family = "wasm"))]
mod tests;

mod files {
    //! The node's file store, as this service uses it. "b" + the digest in
    //! hex is a block; "p" + the same + 32 hex digits of one attempt's own
    //! is one being written (`Pending`).
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn fileAppend(name: *const u8, name_len: u32, data: *const u8, data_len: u32) -> i32;
        fn fileCommit(pending: *const u8, pending_len: u32, name: *const u8, name_len: u32) -> i32;
        fn fileRemove(name: *const u8, name_len: u32, pending: u32) -> i32;
        /// The file's size; -1: no such file.
        fn fileSize(name: *const u8, name_len: u32, pending: u32) -> i64;
        /// The file's bytes from `offset` into `dest`, whose room is the
        /// length asked for; their number, or -1: no such file.
        fn fileRead(
            name: *const u8,
            name_len: u32,
            offset: u64,
            dest: *mut u8,
            dest_size: i32,
        ) -> i64;
    }

    /// At most `length` bytes of the file `name` from `at`. (A destination
    /// has room: one of none would ask the node to place the bytes itself.)
    fn part(name: &str, at: u64, length: usize) -> Option<Vec<u8>> {
        let mut out = vec![0u8; length.max(1)];
        let n = unsafe {
            fileRead(
                name.as_ptr(),
                name.len() as u32,
                at,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        if n < 0 {
            return None;
        }
        out.truncate((n as usize).min(length));
        Some(out)
    }

    /// A whole block's bytes (at most 1 MiB).
    pub fn read(digest: &[u8; 32]) -> Option<Vec<u8>> {
        part(&name('b', digest), 0, xfiles_wire::MAX_BLOCK)
    }

    /// Part of a stored file by its name (what a reply has the node send: `<name>;<at>;<length>`).
    pub fn read_part(sent: &str) -> Option<Vec<u8>> {
        let mut words = sent.split(';');
        let (name, at, length) = (
            words.next()?,
            words.next()?.parse::<u64>().ok()?,
            words.next()?.parse::<u64>().ok()?,
        );
        if length > xfiles_wire::MAX_BLOCK as u64 {
            return None;
        }
        part(name, at, length as usize)
    }

    pub fn name(kind: char, digest: &[u8; 32]) -> String {
        format!("{kind}{}", xfiles_wire::hex(digest))
    }

    pub fn size(name: &str) -> Option<u64> {
        let n = unsafe { fileSize(name.as_ptr(), name.len() as u32, 0) };
        (n >= 0).then_some(n as u64)
    }

    /// A block's file being written by ONE ATTEMPT, under a pending name
    /// of its own: "p", the block's digest, and 128 bits the node drew for
    /// this attempt. The node runs requests on several threads, and two of
    /// them may store one block at the same time. Under one name each
    /// removed, continued or committed what the other wrote, and a file
    /// that is not the block came to stand under the block's name
    /// (gofractally/psibase#3353). Now each writes a file that no other
    /// attempt names. A commit that finds the block's file there has its
    /// own file dropped by the node and is answered yes; two commits in
    /// the same instant may both rename, the second replacing the first's
    /// file with the same bytes.
    /// (Two attempts on one block draw the same bits with a chance of 1 in
    /// 2^128. Nothing is kept to make the names differ, so they differ
    /// across threads and across a restart of the node alike.)
    ///
    /// When this is dropped the file is removed from the node's store,
    /// unless it was committed under its final name: whichever way `store`
    /// returns, it leaves no pending file behind, unless the removal
    /// itself fails (its answer is not looked at)
    /// (gofractally/psibase#3346).
    ///
    /// NOT SO when the node ends the request during the append, between
    /// it and the commit, or during the commit (the node stops there,
    /// say): nothing is dropped, and the
    /// file stays in the node's pending folder. No later attempt has its
    /// name, and a service has no call that lists the folder: nothing in
    /// this service removes that file.
    struct Pending {
        name: String,
        committed: bool,
    }

    impl Pending {
        /// A new attempt to store the block `digest`. (Its name is 97
        /// characters, 1 + 64 + 32, of the 128 lower-case letters or
        /// digits the node takes.)
        fn new(digest: &[u8; 32]) -> Pending {
            let mut attempt = [0u8; 16];
            unsafe { psibase::native_raw::getRandom(attempt.as_mut_ptr(), attempt.len()) };
            Pending {
                name: format!("{}{}", name('p', digest), xfiles_wire::hex(&attempt)),
                committed: false,
            }
        }

        fn append(&mut self, data: &[u8]) -> bool {
            unsafe {
                fileAppend(
                    self.name.as_ptr(),
                    self.name.len() as u32,
                    data.as_ptr(),
                    data.len() as u32,
                ) == 0
            }
        }

        /// The file gets its final name. Refused, it is removed.
        fn commit(mut self, final_name: &str) -> bool {
            self.committed = unsafe {
                fileCommit(
                    self.name.as_ptr(),
                    self.name.len() as u32,
                    final_name.as_ptr(),
                    final_name.len() as u32,
                ) == 0
            };
            self.committed
        }
    }

    impl Drop for Pending {
        fn drop(&mut self) {
            if !self.committed {
                unsafe { fileRemove(self.name.as_ptr(), self.name.len() as u32, 1) };
            }
        }
    }

    /// Writes a whole block under its name, if it is not there yet (ONE
    /// COPY, however many accounts keep it; the owner: "the client should
    /// *think* it uploaded twice, but the server should still dedup").
    pub fn store(digest: &[u8; 32], data: &[u8]) -> bool {
        let final_name = name('b', digest);
        if size(&final_name).is_some() {
            return true;
        }
        let mut pending = Pending::new(digest);
        pending.append(data) && pending.commit(&final_name)
    }

    pub fn remove(digest: &[u8; 32]) {
        let final_name = name('b', digest);
        unsafe {
            fileRemove(final_name.as_ptr(), final_name.len() as u32, 0);
        }
    }

    #[cfg(all(test, not(target_family = "wasm")))]
    mod host_tests;
}

fn digest_of(sum: &Checksum256) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(sum.as_ref());
    out
}

#[psibase::service(name = "x-files", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{
        files, DEFAULT_QUOTA, FREE_AT_ONCE, MAX_CHALLENGES_A_SECOND, MAX_SESSIONS, RELAY_SEEN_MS,
        REMOVING_MS, SWEEP,
    };
    use psibase::services::x_admin::Wrapper as XAdmin;
    use psibase::*;
    use xfiles_wire as wire;

    const X_HTTP: AccountNumber = account!("x-http");
    const HOSTS: AccountNumber = hosts::Wrapper::SERVICE;
    const KEY_ROOTS: AccountNumber = key_roots::Wrapper::SERVICE;

    // ---- replies -----------------------------------------------------------

    /// ANY PAGE MAY READ AN ANSWER. Nothing here is answered on the
    /// strength of something a browser adds by itself: no cookie is read,
    /// and what says who asks is a token only the account's own client
    /// holds. What keeps a page from contacting a host at all is the
    /// page's own policy and the dock's list, not this.
    fn cors() -> Vec<HttpHeader> {
        vec![
            HttpHeader::new("Access-Control-Allow-Origin", "*"),
            HttpHeader::new("Access-Control-Allow-Methods", "GET, POST, OPTIONS"),
            HttpHeader::new("Access-Control-Allow-Headers", "Authorization, Content-Type, Range"),
            HttpHeader::new("Access-Control-Max-Age", "600"),
            HttpHeader::new("Access-Control-Expose-Headers", "X-Files-State, X-Files-Size, X-Files-Owed, X-Files-Grace, X-Files-Balance, Retry-After, Content-Range, Accept-Ranges, Content-Length, ETag"),
            HttpHeader::new("Cache-Control", "no-store"),
        ]
    }

    /// 503 with its reason as a word a client can act on (`X-Files-State`:
    /// `wire::state::*`), beside the words for a person.
    fn unready(why: (&'static str, &'static str)) -> Option<HttpReply> {
        let mut headers = cors();
        headers.push(HttpHeader::new("X-Files-State", why.0));
        headers.push(HttpHeader::new("Retry-After", "10"));
        Some(HttpReply {
            status: 503,
            contentType: "text/plain".into(),
            body: why.1.as_bytes().to_vec().into(),
            headers,
        })
    }

    /// A refusal with its reason as a word (`X-Files-State`).
    fn refused(status: u16, state: &str, message: &str) -> Option<HttpReply> {
        let mut headers = cors();
        headers.push(HttpHeader::new("X-Files-State", state));
        Some(HttpReply {
            status,
            contentType: "text/plain".into(),
            body: message.as_bytes().to_vec().into(),
            headers,
        })
    }

    /// What an account has used this month, what it may: the three figures.
    #[derive(Clone, Copy, Default)]
    struct Owed {
        /// All the account used here that the host has not drawn for.
        owed: u64,
        grace: u64,
        /// None: this node does not read deposits.
        balance: Option<u64>,
        /// The node's administrator carries this account.
        unlimited: bool,
    }
    impl Owed {
        /// Nothing is left. (A host that charges nothing never says so.)
        fn over(&self) -> bool {
            !self.unlimited && self.owed > self.grace.saturating_add(self.balance.unwrap_or(0))
        }
    }

    fn over_allowance(owed: Owed) -> Option<HttpReply> {
        let mut reply = refused(429, wire::state::OVER_ALLOWANCE, "what this account used here this month is more than it has paid for and than this host lets an account run up")?;
        reply
            .headers
            .push(HttpHeader::new("X-Files-Owed", &owed.owed.to_string()));
        reply
            .headers
            .push(HttpHeader::new("X-Files-Grace", &owed.grace.to_string()));
        if let Some(balance) = owed.balance {
            reply
                .headers
                .push(HttpHeader::new("X-Files-Balance", &balance.to_string()));
        }
        Some(reply)
    }

    /// The reply that has the node send (part of) one stored block: the
    /// bytes `at..at+length` of it, as bytes `from..` of something `whole`
    /// long. `ranged`: the request asked for a part (206).
    fn send(
        digest: &[u8; 32],
        at: u64,
        length: u64,
        from: u64,
        whole: u64,
        ranged: bool,
        content_type: &str,
        mut headers: Vec<HttpHeader>,
    ) -> Option<HttpReply> {
        headers.push(HttpHeader::new("Accept-Ranges", "bytes"));
        if ranged {
            headers.push(HttpHeader::new(
                "Content-Range",
                &format!("bytes {from}-{}/{whole}", from + length.max(1) - 1),
            ));
        }
        headers.push(HttpHeader::new(
            "X-Psibase-Send-File",
            &format!("{};{at};{length}", files::name('b', digest)),
        ));
        Some(HttpReply {
            status: if ranged { 206 } else { 200 },
            contentType: content_type.into(),
            body: Vec::new().into(),
            headers,
        })
    }

    fn unsatisfiable(whole: u64) -> Option<HttpReply> {
        let mut headers = cors();
        headers.push(HttpHeader::new(
            "Content-Range",
            &format!("bytes */{whole}"),
        ));
        Some(HttpReply {
            status: 416,
            contentType: "text/plain".into(),
            body: b"no such bytes".to_vec().into(),
            headers,
        })
    }

    const NOT_SET_UP: (&str, &str) = (
        wire::state::NOT_SET_UP,
        "this node's owner has not said which host it is",
    );
    const NO_RELAY_SECRET: (&str, &str) = (
        wire::state::NO_RELAY_SECRET,
        "this host has no relay set up: no administrator has typed the relay's secret into the node's vault",
    );
    const LOCKED: (&str, &str) = (wire::state::LOCKED, "this host cannot sign now: its node's vault is locked, or the node has none yet (an administrator signs in at the node's admin page; after every start of the node)");

    fn text(status: u16, message: &str) -> Option<HttpReply> {
        Some(HttpReply {
            status,
            contentType: "text/plain".into(),
            body: message.as_bytes().to_vec().into(),
            headers: cors(),
        })
    }

    thread_local! {
        /// The request being answered asked for `application/json`.
        static AS_JSON: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
        /// Blocks whose last pin went while this request was answered: their files are removed when it has
        /// been (`retire`, which looks at each block's row again and removes nothing that has a pin).
        static FREED: core::cell::RefCell<Vec<[u8; 32]>> = const { core::cell::RefCell::new(Vec::new()) };
    }

    /// THE WINDOW of this host (`wire::live`).
    fn window_ms() -> u64 {
        config().map_or(wire::live::WINDOW_MS, |c| {
            if c.window_ms == 0 {
                wire::live::WINDOW_MS
            } else {
                c.window_ms
            }
        })
    }

    /// A pin of the block went (INSIDE A WRITE): its count goes down, and with the last its file is to go.
    /// (INSIDE A WRITE.) The host's own count of files and pins moves.
    fn disk(change: impl FnOnce(&mut Disk)) {
        let table = DiskTable::new();
        let mut row = table.get_index_pk().get(&()).unwrap_or_default();
        change(&mut row);
        table.put(&row).unwrap();
    }

    fn unpin(blocks: &BlockTable, digest: &Checksum256) {
        if let Some(mut block) = blocks.get_index_pk().get(digest) {
            disk(|d| {
                d.pins = d.pins.saturating_sub(1);
                d.pin_bytes = d.pin_bytes.saturating_sub(block.size as u64);
            });
            // (The row stays, with no pin, until its file is gone: `retire`.)
            let (kept, last) = wire::keep::unpin(wire::keep::Kept {
                pins: block.pins,
                removing_ms: block.removing_ms,
            });
            block.pins = kept.pins;
            blocks.put(&block).unwrap();
            if last {
                // (Written down in this same write: a node that stops before the file is removed still knows.)
                ToFreeTable::new()
                    .put(&ToFree {
                        digest: digest.clone(),
                    })
                    .unwrap();
                FREED.with(|freed| freed.borrow_mut().push(crate::digest_of(digest)));
            }
        }
    }

    /// A record: pssz, or (to `Accept: application/json`) the same record
    /// as psio writes it in JSON, for a page that only shows it. What is
    /// SIGNED is checked from the pssz bytes.
    fn packed<T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::json::JsonText>(
        value: &T,
    ) -> Option<HttpReply> {
        if AS_JSON.with(|j| j.get()) {
            return Some(HttpReply {
                status: 200,
                contentType: "application/json".into(),
                body: psio::to_ijson(value).into_bytes().into(),
                headers: cors(),
            });
        }
        Some(HttpReply {
            status: 200,
            contentType: "application/octet-stream".into(),
            body: psio::to_pssz(value).into(),
            headers: cors(),
        })
    }

    fn now_ms() -> u64 {
        let mut nanos = 0u64;
        unsafe { native_raw::clockTimeGet(0, &mut nanos) };
        nanos / 1_000_000
    }

    fn random<const N: usize>() -> [u8; N] {
        let mut out = [0u8; N];
        unsafe { native_raw::getRandom(out.as_mut_ptr(), N) };
        out
    }

    fn id_of(bytes: &[u8]) -> Checksum256 {
        wire::sha256(bytes).into()
    }

    // ---- the chain, at the head block --------------------------------------

    struct Head {
        chain_id: [u8; 32],
        block: u32,
        block_ms: u64,
    }

    /// The head block this node has, or why it cannot vouch for the chain.
    fn head(now: u64) -> Result<Head, (&'static str, &'static str)> {
        let db = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status: Option<StatusRow> = kv_get(&db, &status_key()).ok().flatten();
        let Some(status) = status else {
            return Err((wire::state::NO_CHAIN, "this node has no chain yet"));
        };
        let Some(head) = status.head else {
            return Err((wire::state::NO_CHAIN, "this node has no chain yet"));
        };
        let block_ms = u64::from(head.header.time.ticks()) * 1000;
        if now.saturating_sub(block_ms) > wire::MAX_LAG_MS {
            return Err((
                wire::state::CATCHING_UP,
                "this host is catching up with the network. Try again shortly",
            ));
        }
        let mut chain_id = [0u8; 32];
        chain_id.copy_from_slice(status.chainId.as_ref());
        Ok(Head {
            chain_id,
            block: head.header.blockNum,
            block_ms,
        })
    }

    fn config() -> Option<Config> {
        ConfigTable::read().get_index_pk().get(&())
    }

    // ---- the node's vault, as this service uses it --------------------------
    //
    // THE OWNER'S RULE: a node-local service holds no private key and no raw
    // secret. Keys belong to the node's vault, which the administrator's
    // passkey unlocks; the vault signs and MACs, by label, and says when it
    // is locked. Every use of a secret in this service goes through the five
    // functions of `vault` below and through nothing else.
    //
    // THE VAULT IS THE NODE'S (`rust/node/psinode/VAULT.md`), asked through
    // the host function `vault`: an administrator's passkey unlocks it, it
    // makes this host's key at the first use, and it is locked again at
    // every start of the node. What it answers and how a rotation is
    // followed is `wire::vault`; here is only the call. There is no other
    // source of a key or a secret in this service, and no door that takes
    // one: a node with no vault, or a locked one, has a host that refuses in
    // words whatever needs a key (503 `locked`) and goes on with the rest.
    mod vault {
        use super::wire;

        /// The labels (the node puts `x-files.` before each): the host's signing key, the key its nonces
        /// are tagged with, the secret it shares with its relay.
        pub use wire::vault::{HOST, NONCE, RELAY};

        /// WHAT THE HOST SIGNS, and nothing else is ever signed with its key: a statement of one of these
        /// kinds, each with its own tag in what is hashed (`wire::challenge_digest`, `ack_digest`,
        /// `statement_digest`: sha256 of the tag and the length-prefixed pssz parts).
        pub enum Statement<'a> {
            /// "I am this account, at this domain, now, in answer to your nonce."
            Challenge(&'a wire::ChallengeSigned),
            /// "I took this root update of yours, at this time, holding this many bytes for you."
            RootAck {
                root: &'a wire::Root,
                signature: &'a [u8],
                host_time_ms: u64,
                host_bytes: u64,
            },
            /// "This is what you used here in this month, and what it costs."
            Month(&'a wire::Statement),
        }
        impl Statement<'_> {
            fn digest(&self) -> [u8; 32] {
                match self {
                    Statement::Challenge(signed) => wire::challenge_digest(signed),
                    Statement::RootAck {
                        root,
                        signature,
                        host_time_ms,
                        host_bytes,
                    } => wire::ack_digest(root, signature, *host_time_ms, *host_bytes),
                    Statement::Month(statement) => wire::statement_digest(statement),
                }
            }
        }

        /// THE CALL: a packed request to the node, its packed reply back.
        struct Node;
        impl wire::vault::Vault for Node {
            fn ask(&mut self, request: &wire::vault::Request) -> wire::vault::Reply {
                #[link(wasm_import_module = "env")]
                extern "C" {
                    fn vault(request: *const u8, request_len: u32) -> i32;
                }
                let packed = psio::to_pssz(request);
                let size = unsafe { vault(packed.as_ptr(), packed.len() as u32) };
                let mut reply = vec![0u8; size.max(0) as usize];
                psibase::native::get_result_into(&mut reply, 0);
                psio::from_pssz(&reply).unwrap_or_else(|_| wire::vault::Reply {
                    error: Some("the node's vault answered what is not a reply".to_string()),
                    ..Default::default()
                })
            }
        }

        /// The vault is locked, or the node has none: nothing below signs or MACs until an administrator
        /// signs in at the node's admin page.
        pub fn locked() -> bool {
            !wire::vault::unlocked(&mut Node)
        }

        /// The key that signs now under a label (its epoch, its 33 bytes, the prepared next one); or the
        /// vault's own words for why there is none.
        pub fn signer(label: &str) -> Result<wire::vault::Signer, String> {
            wire::vault::signer(&mut Node, label)
        }

        /// The public key of a signing label (33 bytes): the key that signs now.
        pub fn public_key(label: &str) -> Option<[u8; 33]> {
            signer(label).ok().map(|signer| signer.key)
        }

        /// The signature of `statement` under a signing label: r‖s, low s. By the key that signs now, named
        /// by its epoch.
        pub fn sign(label: &str, statement: &Statement) -> Option<Vec<u8>> {
            let signer = signer(label).ok()?;
            wire::vault::sign(&mut Node, label, &signer, &statement.digest()).ok()
        }

        /// A stored root's ack signed again where the key that signs now is not the one that signed it
        /// (`wire::vault::fresh_ack`). None: it stands as it is, or the vault cannot be asked.
        pub fn fresh_ack(label: &str, ack: &wire::RootAck) -> Option<wire::RootAck> {
            wire::vault::fresh_ack(&mut Node, label, ack).ok().flatten()
        }

        /// HMAC-SHA256 of `bytes` under a MAC label.
        pub fn mac(label: &str, bytes: &[u8]) -> Option<[u8; 32]> {
            wire::vault::mac(&mut Node, label, bytes).ok()
        }

        /// HMAC-SHA1 of `bytes` under the secret an admin typed in at a label (the relay's scheme, which
        /// the vault does not compute: the relay holds the same secret). `Err`: the vault is locked or not
        /// there. `Ok(None)`: it is open and holds no secret at the label. The two are different answers.
        pub fn mac_sha1(label: &str, bytes: &[u8]) -> Result<Option<[u8; 20]>, String> {
            let secret = wire::vault::secret(&mut Node, label)?;
            Ok(secret.map(|secret| wire::hmac_sha1(&secret, bytes)))
        }
    }

    /// A chain service's table, read at the head block. This service is
    /// node-local and privileged: it opens the chain's rows itself, read
    /// only (the `db` service lets a service read only its own).
    fn on_chain<R: TableRecord, T: Table<R>>(service: AccountNumber) -> T {
        T::from_handle(KvHandle::open_direct(
            DbId::Service,
            &psio::to_key(&(service, T::TABLE_INDEX)),
            KvMode::Read,
        ))
    }

    // The signed records use names. A hash is only a lookup key, so use
    // the head block's Accounts table (index 1, primary key 0) to recover
    // the spelling. Never substitute a debug literal into signed bytes.
    // The spelling is in the PRIMARY's row: a sub-account's row holds its
    // own label, which is no part of the name its number is written as.
    fn account_name(id: AccountNumber) -> String {
        if !id.is_hashed() {
            return id.to_string();
        }
        use psibase::services::accounts;
        let accounts = KvHandle::open_direct(
            DbId::Service,
            &psio::to_key(&(accounts::Wrapper::SERVICE, 1u16, 0u8)),
            KvMode::Read,
        );
        let row_of = |id: AccountNumber| {
            kv_get::<accounts::Account, _>(&accounts, &id)
                .ok()
                .flatten()
                .filter(|row| row.accountNum == id)
        };
        let Some(row) = row_of(id) else {
            return String::new();
        };
        if !id.is_subaccount() {
            return row.numbered_name(&row);
        }
        row_of(id.base())
            .map(|primary| row.numbered_name(&primary))
            .unwrap_or_default()
    }

    fn account_of(name: &str) -> Option<AccountNumber> {
        let id = AccountNumber::new(wire::number_of(name)?);
        (!id.is_hashed() || account_name(id) == name).then_some(id)
    }

    fn my_row(me: AccountNumber) -> Option<hosts::tables::Host> {
        on_chain::<_, hosts::tables::HostTable>(HOSTS)
            .get_index_pk()
            .get(&me)
    }

    fn my_domains(me: AccountNumber) -> Vec<String> {
        on_chain::<_, hosts::tables::DomainTable>(HOSTS)
            .get_index_pk()
            .range((me, String::new())..)
            .take_while(|d| d.host == me)
            .map(|d| d.domain)
            .collect()
    }

    /// The account's signing key in `app`, from the roots the chain has
    /// for it now, and their version.
    fn app_sig_key(
        account: AccountNumber,
        app: AccountNumber,
    ) -> Result<([u8; 33], u32), &'static str> {
        let Some(roots) = on_chain::<_, key_roots::tables::RootsTable>(KEY_ROOTS)
            .get_index_pk()
            .get(&account)
        else {
            return Err("this account has published no key roots: it cannot use a host yet");
        };
        if roots.suite != psibase_app_keys::SUITE {
            return Err("this account's key roots are of a kind this host does not know");
        }
        let root = psibase_app_keys::Xpub::decode(&roots.sig_root)
            .map_err(|_| "this account's key roots cannot be read")?;
        let key = psibase_app_keys::app_public(&root, app.value)
            .map_err(|_| "this account has no key in this app")?;
        Ok((key, roots.version))
    }

    /// The domain a request came to: its host without `x-files.` and
    /// without a port.
    fn domain_of(request: &HttpRequest) -> Option<String> {
        let host = request.host.split(':').next()?;
        host.strip_prefix("x-files.").map(str::to_string)
    }

    // ---- who asks ----------------------------------------------------------

    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Who {
        account: AccountNumber,
        app: AccountNumber,
    }

    fn bearer(request: &HttpRequest, now: u64) -> Option<Who> {
        let token = wire::from_hex(
            request
                .get_header("authorization")?
                .strip_prefix("Bearer ")?,
        )?;
        if token.len() != 32 {
            return None;
        }
        let row = SessionTable::read().get_index_pk().get(&id_of(&token))?;
        // (One row of the chain read at each request: the roots the account has now.)
        let roots = on_chain::<_, key_roots::tables::RootsTable>(KEY_ROOTS)
            .get_index_pk()
            .get(&row.account)
            .map(|roots| roots.version);
        (row.exp_ms > now && roots == Some(row.roots)).then_some(Who {
            account: row.account,
            app: row.app,
        })
    }

    // ---- what an account uses ----------------------------------------------

    fn period_of(ms: u64) -> u32 {
        wire::period_of(ms)
    }

    /// The account's row brought to `now`. EACH MONTH THAT ENDED SINCE THE
    /// ROW WAS LAST TOUCHED is handed to `closed` as it stood at its end
    /// (`wire::advance`: what was stored is counted in each month for
    /// exactly the time it was stored in it).
    fn advance(mut row: Usage, now: u64, mut closed: impl FnMut(&Usage)) -> Usage {
        let mut meter = wire::Meter {
            bytes: row.bytes,
            period: row.period,
            byte_ms: row.byte_ms,
            at_ms: row.at_ms,
        };
        wire::advance(&mut meter, now, |ended| {
            row.period = ended.period;
            row.byte_ms = ended.byte_ms;
            row.at_ms = ended.at_ms;
            closed(&row);
            row.bytes_in = 0;
            row.bytes_out = 0;
            row.requests = 0;
            row.public_out = 0;
            row.relay_bytes = 0;
        });
        row.period = meter.period;
        row.byte_ms = meter.byte_ms;
        row.at_ms = meter.at_ms;
        row
    }

    /// How many apps the account has a row for here (counted no further than one past the most it may have).
    fn apps_of(account: AccountNumber) -> usize {
        UsageTable::read()
            .get_index_pk()
            .range((account, AccountNumber::new(0))..)
            .take_while(|row| row.account == account)
            .take(wire::MAX_APPS + 1)
            .count()
    }

    /// Whether this node holds anything under (account, app) beside its usage row: a block, a root, a relay
    /// credential it gave, or a permission it took.
    fn holds(who: &Who) -> bool {
        let key = (who.account, who.app);
        PinTable::read()
            .get_index_pk()
            .range((who.account, who.app, Checksum256::from([0u8; 32]))..)
            .next()
            .is_some_and(|pin| pin.account == who.account && pin.app == who.app)
            || RootTable::read().get_index_pk().get(&key).is_some()
            || IceTable::read().get_index_pk().get(&key).is_some()
            || PermitSeenTable::read().get_index_pk().get(&key).is_some()
    }

    /// AN APP'S NAME THAT IS DONE WITH GIVES ITS PLACE UP. INSIDE A WRITE, when the account has `MAX_APPS`
    /// apps here and opens a session under one more: the row of ONE app goes (the one written longest ago
    /// first), if the account KEEPS NOTHING under it (no byte, no block, no root, nothing this node holds for
    /// it), and it has USED NOTHING SINCE ITS LAST MONTH WAS CLOSED (the months that ended are closed here
    /// first, so what they cost stays what the account owes: `ChargedTable` is the account's, not the app's;
    /// and nothing is stored or moved in the month that is open, so no money goes with the row). Its
    /// sessions go with it: no request of a session ever makes a row. True: a place is free.
    ///
    /// A row that keeps a byte, or has anything of the open month still to pay, is never removed; then
    /// the account stays at `MAX_APPS` and the new name is refused.
    fn make_room(usage: &UsageTable, account: AccountNumber, now: u64) -> bool {
        let mut rows: Vec<Usage> = usage
            .get_index_pk()
            .range((account, AccountNumber::new(0))..)
            .take_while(|row| row.account == account)
            .take(wire::MAX_APPS)
            .filter(|row| row.bytes == 0 && row.blocks == 0)
            .collect();
        rows.sort_by_key(|row| row.at_ms);
        for stored in rows {
            let who = Who {
                account,
                app: stored.app,
            };
            if holds(&who) {
                continue;
            }
            let row = step(&who, stored, now);
            if row.byte_ms != 0 || moved(&row) != 0 {
                usage.put(&row).unwrap();
                continue;
            }
            usage.erase(&row.pk());
            let sessions = SessionTable::new();
            let open: Vec<Session> = sessions
                .get_index_by_account()
                .range((account, who.app, 0u64, Checksum256::from([0u8; 32]))..)
                .take_while(|session| session.account == account && session.app == who.app)
                .collect();
            for session in open {
                sessions.erase(&session.id);
            }
            return true;
        }
        false
    }

    fn stored_usage(who: &Who, now: u64) -> Usage {
        UsageTable::read()
            .get_index_pk()
            .get(&(who.account, who.app))
            .unwrap_or(Usage {
                account: who.account,
                app: who.app,
                at_ms: now,
                period: period_of(now),
                ..Default::default()
            })
    }

    /// What the account uses, as of now. Reads only.
    fn usage(who: &Who, now: u64) -> Usage {
        advance(stored_usage(who, now), now, |_| {})
    }

    /// The same, INSIDE A WRITE: a month that ended is written down as it
    /// ended (`PeriodTable`), with the host's prices as the chain has them
    /// now and the account's last root. The caller puts the row.
    ///
    /// AND THE HOST FREES BY ITSELF HERE: every block of the account in the
    /// app that was stored, never adopted by a root update, and whose time
    /// has passed goes first, EACH AT ITS OWN TIME (the row is brought to
    /// that time, the block's bytes leave it, and it goes on), so what the
    /// account is charged for the block ends at `free_at_ms` whenever this
    /// runs. Every change of a usage row goes through here, so no row is
    /// ever brought past a block's time with the block still in it (but
    /// where more than `FREE_AT_ONCE` are due at once: the rest go at the
    /// next request, and what was counted past their time is taken off
    /// again, within the month).
    fn touch(who: &Who, now: u64) -> Usage {
        let mut row = stored_usage(who, now);
        let pins = PinTable::new();
        let zero = Checksum256::from([0u8; 32]);
        let last = Checksum256::from([0xffu8; 32]);
        let due: Vec<Pin> = pins
            .get_index_by_free()
            .range((who.account, who.app, 0, zero)..=(who.account, who.app, now, last))
            .take(FREE_AT_ONCE)
            .collect();
        if !due.is_empty() {
            let blocks = BlockTable::new();
            for pin in due {
                if pin.due_ms >= row.at_ms {
                    row = step(who, row, pin.due_ms);
                } else {
                    row.byte_ms = row
                        .byte_ms
                        .saturating_sub(pin.size as u128 * (row.at_ms - pin.due_ms) as u128);
                }
                row.bytes = row.bytes.saturating_sub(pin.size as u64);
                row.blocks = row.blocks.saturating_sub(1);
                pins.erase(&pin.pk());
                unpin(&blocks, &pin.digest);
            }
        }
        step(who, row, now)
    }

    /// The row brought to `now` INSIDE A WRITE, months that ended written down.
    fn step(who: &Who, stored: Usage, now: u64) -> Usage {
        if stored.period >= period_of(now) {
            return advance(stored, now, |_| {});
        }
        let prices = config().and_then(|c| my_row(c.account)).unwrap_or_default();
        let block = head(now).map_or(0, |h| h.block);
        let root = stored_ack(who);
        let periods = PeriodTable::new();
        advance(stored, now, |row| {
            periods
                .put(&Closed {
                    account: row.account,
                    app: row.app,
                    period: row.period,
                    bytes: row.bytes,
                    blocks: row.blocks,
                    byte_ms: row.byte_ms,
                    bytes_in: row.bytes_in,
                    bytes_out: row.bytes_out,
                    public_out: row.public_out,
                    relay_bytes: row.relay_bytes,
                    requests: row.requests,
                    storage_price: prices.storage_price,
                    net_price: prices.net_price,
                    cpu_price: prices.cpu_price,
                    block,
                    closed_ms: now,
                    root_sequence: root.as_ref().map_or(0, |a| a.root.sequence),
                    root_hash: root.as_ref().map_or(Vec::new(), |a| {
                        wire::sha256(&psio::to_pssz(&a.root)).to_vec()
                    }),
                    grace: GraceTable::read()
                        .get_index_pk()
                        .get(&row.account)
                        .map_or(prices.credit_limit, |g| g.grace),
                })
                .unwrap();
            // What the month cost is owed from here on, whatever the prices become.
            let charged = ChargedTable::new();
            let mut all = charged.get_index_pk().get(&row.account).unwrap_or(Charged {
                account: row.account,
                closed: 0,
            });
            all.closed += wire::charge(
                row.byte_ms,
                moved(row),
                prices.storage_price,
                prices.net_price,
            ) as u128;
            charged.put(&all).unwrap();
        })
    }

    fn moved(row: &Usage) -> u128 {
        row.bytes_in as u128
            + row.bytes_out as u128
            + row.public_out as u128
            + row.relay_bytes as u128
    }

    /// What `account` has paid this host in advance, the host has not
    /// drawn, AND THE HOST CAN RELY ON: the row of the deposit's address in
    /// the token ledger, less what a notice the account gave will free
    /// (`hosts::deposits::relied_on`: from the moment notice is given,
    /// what is under it is money that leaves, and nothing new is used
    /// against it). NOTHING where the account set this host no cap
    /// (`hosts::deposits::counted`): the chain lets the host draw none
    /// of it. Read by this node itself, each time. None: deposits
    /// are not set up on this network.
    fn balance_of(me: AccountNumber, account: AccountNumber) -> Option<u64> {
        use psibase::services::tokens;
        let token = on_chain::<_, hosts::tables::ConfigTable>(HOSTS)
            .get_index_pk()
            .get(&())?
            .token;
        let key = tokens::address_key(token, &hosts::deposits::address(HOSTS, account, me));
        let ledger = KvHandle::open_direct(
            DbId::Service,
            &psio::to_key(&(tokens::Wrapper::SERVICE, tokens::ADDRESS_TABLE)),
            KvMode::Read,
        );
        let balance = psibase::kv_get_bytes(&ledger, &key)
            .and_then(|row| psio::from_pssz::<tokens::AddressRow>(&row).ok())
            .map_or(0, |row| row.amount);
        let notice = on_chain::<_, hosts::tables::NoticeTable>(HOSTS)
            .get_index_pk()
            .get(&(account, me))
            .map(|n| (n.amount, n.claimed));
        let claimed = on_chain::<_, hosts::tables::ClaimedTable>(HOSTS)
            .get_index_pk()
            .get(&(me, account))
            .map_or(0, |c| c.total);
        // NO CAP, NO DEPOSIT: where the account set this host no cap (or took it away), the host can draw
        // nothing of what is at the address, and counts none of it.
        let month = hosts::deposits::period_of((now_ms() / 1_000) as u32);
        let cap = on_chain::<_, hosts::tables::CapTable>(HOSTS)
            .get_index_pk()
            .get(&(account, me))
            .map(|row| row.at(month).cap);
        Some(hosts::deposits::counted(
            hosts::deposits::relied_on(balance, notice, claimed),
            cap,
        ))
    }

    /// WHAT BOUNDS WHAT AN ACCOUNT CAN USE HERE (and so what its public
    /// files can cost it): what it paid in advance (its deposit on chain),
    /// plus what this host lets an account run up: `credit_limit` in the
    /// host's own listing, or the administrator's figure for the account.
    ///
    /// WHAT IT OWES does not start again with a month: every closed
    /// month's charge (`ChargedTable`), plus its months still open in
    /// every app at the host's prices now, less all the host has drawn on
    /// chain. `row`: the asking app's counters, brought up to now.
    fn owed(row: &Usage) -> Owed {
        let mine = config().and_then(|c| my_row(c.account)).unwrap_or_default();
        let own = wire::charge(row.byte_ms, moved(row), mine.storage_price, mine.net_price);
        owed_with(row.account, row.app, own as u128, row.at_ms)
    }

    /// The same OUTSIDE A WRITE, from the app's row as it is stored: a
    /// month of it that ended and is not written down yet (`step` does
    /// that at the next write) is priced here, so that what is owed does
    /// not fall at the turn of a month until somebody writes.
    fn owed_read(who: &Who, now: u64) -> Owed {
        let mine = config().and_then(|c| my_row(c.account)).unwrap_or_default();
        let own = unbilled(&stored_usage(who, now), now, &mine);
        owed_with(who.account, who.app, own, now)
    }

    /// What a row costs from where it was last written up to `now` (`wire::unbilled`).
    fn unbilled(row: &Usage, now: u64, prices: &hosts::tables::Host) -> u128 {
        wire::unbilled(
            &wire::Meter {
                bytes: row.bytes,
                period: row.period,
                byte_ms: row.byte_ms,
                at_ms: row.at_ms,
            },
            moved(row),
            now,
            prices.storage_price,
            prices.net_price,
        )
    }

    /// `own`: what the asking app's own row costs up to `now` and is in no table.
    fn owed_with(account: AccountNumber, app: AccountNumber, own: u128, now: u64) -> Owed {
        let me = config().map(|c| c.account);
        let mine = me.and_then(my_row).unwrap_or_default();
        // THE ACCOUNT'S OTHER APPS, EACH BROUGHT TO NOW (read only): what a row has stored goes on
        // costing while nobody touches it, and a month of it that ended is in `ChargedTable` only once
        // the app's own row is next written. So each is priced from where it was written up to this
        // moment: every month that ended on the way as it ended, and the open one. (There are at most
        // `MAX_APPS` of them: a session for one more is refused.)
        let others: u128 = UsageTable::read()
            .get_index_pk()
            .range((account, AccountNumber::new(0))..)
            .take_while(|r| r.account == account)
            .filter(|r| r.app != app)
            .take(wire::MAX_APPS)
            .map(|r| unbilled(&r, now, &mine))
            .sum();
        let closed = ChargedTable::read()
            .get_index_pk()
            .get(&account)
            .map_or(0, |c| c.closed);
        let drawn = me
            .and_then(|me| {
                on_chain::<_, hosts::tables::ClaimedTable>(HOSTS)
                    .get_index_pk()
                    .get(&(me, account))
            })
            .map_or(0, |c| c.total) as u128;
        // The administrator's figure for this account, where there is one.
        let set = GraceTable::read().get_index_pk().get(&account);
        Owed {
            owed: u64::try_from((closed + others + own).saturating_sub(drawn)).unwrap_or(u64::MAX),
            grace: set.as_ref().map_or(mine.credit_limit, |g| g.grace),
            balance: me.and_then(|me| balance_of(me, account)),
            unlimited: set.is_some_and(|g| g.unlimited),
        }
    }

    /// `/grace`, THE ADMINISTRATOR'S (as `/config`): what single accounts
    /// may run up, where that is not the host's `credit_limit`.
    /// `GET`: the list. `POST {"account": "<name>", "grace": <figure>}`,
    /// `{"account": …, "unlimited": true}`, or `{"account": …}` alone:
    /// back to the host's `credit_limit`.
    fn serve_grace(request: &HttpRequest, now: u64) -> Option<HttpReply> {
        #[derive(serde::Deserialize)]
        struct Set {
            account: String,
            grace: Option<u64>,
            unlimited: Option<bool>,
        }
        if request.method == "POST" {
            let Ok(set) = serde_json::from_slice::<Set>(&request.body) else {
                return text(400, "{\"account\": \"<name>\", \"grace\": <what it may run up> | \"unlimited\": true} (neither: back to the host's credit limit)");
            };
            let Some(account) = account_of(&set.account) else {
                return text(400, "not an account");
            };
            let unlimited = set.unlimited == Some(true);
            if unlimited && set.grace.is_some() {
                return text(400, "a figure or unlimited, not both");
            }
            subjective_tx! {
                let table = GraceTable::new();
                if unlimited || set.grace.is_some() {
                    table.put(&Grace { account, grace: set.grace.unwrap_or(0), unlimited, set_ms: now }).unwrap();
                } else {
                    table.erase(&account);
                }
            }
        } else if request.method != "GET" {
            return text(405, "GET or POST /grace");
        }
        let rows: Vec<serde_json::Value> = GraceTable::read()
            .get_index_pk()
            .iter()
            .take(wire::LIST_PAGE)
            .map(|g| {
                if g.unlimited {
                    serde_json::json!({ "account": account_name(g.account), "unlimited": true })
                } else {
                    serde_json::json!({ "account": account_name(g.account), "grace": g.grace })
                }
            })
            .collect();
        let default = config()
            .and_then(|c| my_row(c.account))
            .map_or(0, |row| row.credit_limit);
        Some(HttpReply {
            status: 200,
            contentType: "application/json".into(),
            body: serde_json::json!({ "default": default, "accounts": rows })
                .to_string()
                .into_bytes()
                .into(),
            headers: cors(),
        })
    }

    // ---- the operator's doors ---------------------------------------------
    //
    // `/config`, `/grace`, `/relay-usage`: ANSWERED ON
    // THE NODE'S OWN (UNIX) SOCKET AND ON NO OTHER. Whoever can open that
    // socket file is the operator: the node's set-up decides who that is,
    // by the file's permissions. Nothing that arrives over TCP is heard
    // here, whatever it carries: not loopback, not an admin sign-in, not an
    // admin token, not basic auth (x-admin's own check admits all of
    // those, for its own doors). What a proxy on that socket passes on from
    // another address is refused by x-admin's check, which is asked too.
    // No page is answered: a request that names an `Origin` is refused, no
    // answer carries a header that would let a page read it, and what is
    // posted must say it is JSON (which no page can send across origins
    // without asking first, and the asking is refused).

    const OPERATOR: [&str; 3] = ["/config", "/relay-usage", "/grace"];

    fn on_node_socket(socket: Option<i32>) -> bool {
        let Some(fd) = socket else { return false };
        let db = KvHandle::new(DbId::NativeSession, &[], KvMode::Read);
        let row: Option<SocketRow> = kv_get(&db, &socket_key(fd)).ok().flatten();
        matches!(
            row.map(|row| row.info),
            Some(SocketInfo::HttpSocketInfo(HttpSocketInfo {
                endpoint: Some(SocketEndpoint::LocalEndpoint(_)),
                ..
            }))
        )
    }

    /// Why this request is not the operator's; None: it is.
    fn not_the_operator(request: &HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        let no = |status: u16, message: &str| {
            Some(HttpReply {
                status,
                contentType: "text/plain".into(),
                body: message.as_bytes().to_vec().into(),
                headers: Vec::new(),
            })
        };
        if !on_node_socket(socket) {
            return no(403, "this door is answered on the node's own socket only");
        }
        if request.get_header("origin").is_some() {
            return no(403, "this door answers no page");
        }
        if let Some(refused) = XAdmin::call().checkAuth(request.clone(), socket) {
            return Some(refused);
        }
        if request.method == "POST"
            && !request
                .contentType
                .to_ascii_lowercase()
                .starts_with("application/json")
        {
            return no(415, "post application/json");
        }
        None
    }

    // ---- the doors ---------------------------------------------------------

    fn serve_config(request: &HttpRequest) -> Option<HttpReply> {
        // (A node has an administrator only while its vault is open, so the vault has a key here. Should it
        // give none all the same, this door answers as every door does without its keys, and sets nothing.)
        let Ok(signer) = vault::signer(vault::HOST) else {
            return unready(LOCKED);
        };
        #[derive(serde::Deserialize)]
        struct Set {
            account: String,
            quota: Option<u64>,
            /// The relay's addresses; `[]` ends it. Absent: as before. (Its secret is the vault's `x-files.relay`, typed in by an administrator.)
            relay: Option<Vec<String>>,
            /// THE WINDOW (`wire::live`), in milliseconds; absent: as before. Never under an hour, but on a
            /// host for tests (`test_window`), which then says so in `/v1/whoami`.
            window_ms: Option<u64>,
            test_window: Option<bool>,
            /// On a host for tests only: see `TestTable`.
            test_stop_before_free: Option<bool>,
        }
        if request.method == "POST" {
            let Ok(set) = serde_json::from_slice::<Set>(&request.body) else {
                return text(400, "{\"account\": \"<the host's account>\", \"quota\": <bytes kept for each account, optional>, \"relay\": [\"stun:...\", \"turn:...\"] (optional)}");
            };
            let Some(account) = account_of(&set.account) else {
                return text(400, "not an account");
            };
            if let Some(urls) = &set.relay {
                let ok = urls.len() <= 8
                    && urls.iter().all(|u| {
                        u.len() <= 200
                            && (u.starts_with("stun:")
                                || u.starts_with("turn:")
                                || u.starts_with("turns:"))
                            && u.bytes().all(|b| b.is_ascii_graphic())
                    });
                if !ok {
                    return text(400, "a relay's addresses begin with stun:, turn: or turns:");
                }
            }
            let mut window_refused;
            subjective_tx! {
                let table = ConfigTable::new();
                let old = table.get_index_pk().get(&()).unwrap_or_default();
                let test_window = set.test_window.unwrap_or(old.test_window);
                let window = set.window_ms.unwrap_or(old.window_ms);
                window_refused = window != 0 && !wire::live::window_ok(window, test_window);
                if !window_refused {
                    if let Some(stop) = set.test_stop_before_free {
                        TestTable::new().put(&Test { stop_before_free: stop && test_window }).unwrap();
                    }
                    table.put(&Config { account, quota: set.quota.unwrap_or(if old.quota == 0 { DEFAULT_QUOTA } else { old.quota }), relay_urls: set.relay.clone().unwrap_or(old.relay_urls), window_ms: window, test_window }).unwrap();
                }
            }
            if window_refused {
                return text(400, "a host's window is an hour or more: under that, blocks of a slow upload are freed before their root update (a host for tests sets \"test_window\": true, and says so to every client)");
            }
        } else if request.method != "GET" {
            return text(405, "GET or POST /config");
        }
        let config = config();
        let on_chain = config
            .as_ref()
            .and_then(|c| my_row(c.account))
            .map(|row| row.host_key);
        let kept = DiskTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default();
        let body = serde_json::json!({
            "account": config.as_ref().map(|c| account_name(c.account)).unwrap_or_default(),
            // THE KEY THAT SIGNS NOW, as the node's vault says it.
            "key": wire::hex(&signer.key),
            "epoch": signer.epoch,
            // A rotation an administrator has prepared: the key to publish next (`hosts.setKey`), before it signs.
            "next_key": signer.next.map(|key| wire::hex(&key)),
            // Whether the key on chain for this account IS the key that signs: a host for which it is not
            // can be verified by nobody.
            "published": on_chain.as_ref().is_some_and(|key| wire::vault::published(key, &signer)),
            "quota": config.as_ref().map(|c| c.quota).unwrap_or(DEFAULT_QUOTA),
            "relay": config.as_ref().map(|c| c.relay_urls.clone()).unwrap_or_default(),
            "window_ms": window_ms(),
            "test_window": config.as_ref().is_some_and(|c| c.test_window),
            // What is on the disk (each block once) beside what is billed (each account's pin in full).
            "disk": { "files": kept.files, "bytes": kept.file_bytes },
            "billed": { "blocks": kept.pins, "bytes": kept.pin_bytes },
            // (No secret is ever answered, by this door or any other.)
        });
        Some(HttpReply {
            status: 200,
            contentType: "application/json".into(),
            body: body.to_string().into_bytes().into(),
            headers: cors(),
        })
    }

    /// THE RELAY'S REPORT OF WHAT IT CARRIED, from the node's owner (the
    /// same door-keeper as `/config`): one entry for each relay session
    /// that ended, by the relay's own name for it. Each is counted once
    /// into the account's transfer for the month it is reported in.
    fn serve_relay_usage(request: &HttpRequest, now: u64) -> Option<HttpReply> {
        #[derive(serde::Deserialize)]
        struct Entry {
            id: String,
            username: String,
            bytes: u64,
        }
        #[derive(serde::Deserialize)]
        struct Report {
            entries: Vec<Entry>,
        }
        if request.method != "POST" {
            return text(405, "POST /relay-usage");
        }
        let Ok(report) = serde_json::from_slice::<Report>(&request.body) else {
            return text(400, "{\"entries\": [{\"id\": \"<the relay's name for the session>\", \"username\": \"<the relay user name>\", \"bytes\": <sent and received>}]}");
        };
        if report.entries.len() > 1000 {
            return text(413, "at most 1,000 entries at a time");
        }
        let (mut counted, mut again, mut unknown): (u32, u32, u32);
        subjective_tx! {
            (counted, again, unknown) = (0, 0, 0);
            let seen = RelaySeenTable::new();
            let old: Vec<RelaySeen> = seen.get_index_pk().iter().take(2000).filter(|s| s.exp_ms <= now).collect();
            for s in old {
                seen.erase(&s.id);
            }
            for entry in &report.entries {
                let who = wire::ice_user(&entry.username).and_then(|(account, app)| Some(Who { account: account_of(&account)?, app: account_of(&app)? }));
                let Some(who) = who else {
                    unknown += 1;
                    continue;
                };
                let id = id_of(entry.id.as_bytes());
                if entry.id.is_empty() || seen.get_index_pk().get(&id).is_some() {
                    again += 1;
                    continue;
                }
                seen.put(&RelaySeen { id, exp_ms: now + RELAY_SEEN_MS }).unwrap();
                let mut row = touch(&who, now);
                row.relay_bytes = row.relay_bytes.saturating_add(entry.bytes);
                UsageTable::new().put(&row).unwrap();
                counted += 1;
            }
        }
        let body =
            serde_json::json!({ "counted": counted, "counted_before": again, "not_ours": unknown });
        Some(HttpReply {
            status: 200,
            contentType: "application/json".into(),
            body: body.to_string().into_bytes().into(),
            headers: cors(),
        })
    }

    fn serve_whoami(now: u64) -> Option<HttpReply> {
        let config = config();
        let head = head(now).ok();
        let account = config.as_ref().map(|c| c.account);
        packed(&wire::WhoAmI {
            version: wire::VERSION,
            account: account.map(account_name).unwrap_or_default(),
            domains: match (account, &head) {
                (Some(account), Some(_)) => my_domains(account),
                _ => Vec::new(),
            },
            // (The key that signs now; none while the vault is locked: such a host answers no challenge.)
            key: vault::public_key(vault::HOST)
                .map(|key| key.to_vec())
                .unwrap_or_default(),
            block: head.as_ref().map_or(0, |h| h.block),
            block_ms: head.as_ref().map_or(0, |h| h.block_ms),
            features: {
                use wire::feature::*;
                let mut features: Vec<String> = [
                    BLOCKS,
                    ROOTS,
                    PERMISSIONS,
                    RANGE,
                    ALLOWANCE,
                    STATEMENT,
                    ACCOUNT,
                    ENVELOPE,
                    WRITE_BOUND,
                    ORDERS,
                    LIVE_SET,
                ]
                .iter()
                .map(|f| f.to_string())
                .collect();
                if config.as_ref().is_some_and(|c| !c.relay_urls.is_empty()) {
                    features.push(ICE.to_string());
                }
                if config.as_ref().is_some_and(|c| c.test_window) {
                    features.push(TEST_WINDOW.to_string());
                }
                features
            },
            window_ms: window_ms(),
        })
    }

    /// `POST /v1/challenge`, FOR ANYBODY, and so bounded for anybody: it
    /// reads this node's own rows, signs once, and WRITES NOTHING TO DISK
    /// (the nonce it gives is not kept: `wire::host_nonce`). The one
    /// signature is what a stranger can have the host make, so the node
    /// makes at most `MAX_CHALLENGES_A_SECOND` of them, counted in its
    /// memory; beyond that it answers 429 and signs nothing.
    fn serve_challenge(request: &HttpRequest, now: u64) -> Option<HttpReply> {
        let Ok(asked) = psio::from_pssz::<wire::Challenge>(&request.body) else {
            return text(400, "not a challenge");
        };
        if asked.nonce.len() != 32 {
            return text(400, "a challenge's nonce is 32 bytes");
        }
        let Some(config) = config() else {
            return unready(NOT_SET_UP);
        };
        if let Err(why) = head(now) {
            return unready(why);
        }
        // It answers only for the domain the request came to, and only if
        // its account claims that domain on chain.
        if domain_of(request).as_deref() != Some(asked.domain.as_str()) {
            return text(400, "this is not the domain you reached");
        }
        if !my_domains(config.account).contains(&asked.domain) {
            return text(403, "this host has not registered this domain");
        }
        if vault::locked() {
            return unready(LOCKED);
        }
        let second = now / 1000;
        let mut over;
        subjective_tx! {
            let table = SignedTable::new();
            let count = table.get_index_pk().get(&()).filter(|row| row.second == second).map_or(0, |row| row.count);
            over = count >= MAX_CHALLENGES_A_SECOND;
            if !over {
                table.put(&Signed { second, count: count + 1 }).unwrap();
            }
        }
        if over {
            let mut reply = text(429, "this host is answering as many challenges as it does at once: ask again in a second")?;
            reply.headers.push(HttpHeader::new("Retry-After", "1"));
            return Some(reply);
        }
        let Some(host_nonce) = wire::host_nonce(
            |bytes| vault::mac(vault::NONCE, bytes),
            &asked.domain,
            now,
            random::<4>(),
        ) else {
            return unready(LOCKED);
        };
        let signed = wire::ChallengeSigned {
            account: account_name(config.account),
            domain: asked.domain,
            time_ms: now,
            nonce: asked.nonce,
            host_nonce: host_nonce.to_vec(),
        };
        let Some(signature) = vault::sign(vault::HOST, &vault::Statement::Challenge(&signed))
        else {
            return unready(LOCKED);
        };
        packed(&wire::ChallengeAnswer { signed, signature })
    }

    /// `POST /v1/session`, FOR ANYBODY TOO. In the order of what each
    /// check costs, so that what is not an answer to a challenge of this
    /// host's costs it a hash: (1) the nonce's own tag and age, no read;
    /// (2) that it was not taken already, one read; (3) only then the
    /// account's key (three derivations from its roots on chain) and its
    /// signature. A row is written only for a statement an account signed.
    fn serve_session(request: &HttpRequest, now: u64) -> Option<HttpReply> {
        const NOT_FRESH: &str = "this statement was used already, or its nonce is not one of this host's: ask for a new challenge";
        let Ok(asked) = psio::from_pssz::<wire::SessionRequest>(&request.body) else {
            return text(400, "not a session statement");
        };
        let Some(config) = config() else {
            return unready(NOT_SET_UP);
        };
        let head = match head(now) {
            Ok(head) => head,
            Err(why) => return unready(why),
        };
        let Some(domain) = domain_of(request) else {
            return text(400, "not a domain of x-files");
        };
        if vault::locked() {
            return unready(LOCKED);
        }
        let s = &asked.session;
        if !wire::host_nonce_live(
            |bytes| vault::mac(vault::NONCE, bytes),
            &domain,
            &s.host_nonce,
            now,
        ) {
            return text(403, NOT_FRESH);
        }
        let nonce_id = id_of(&s.host_nonce);
        if UsedTable::read().get_index_pk().get(&nonce_id).is_some() {
            return text(403, NOT_FRESH);
        }
        let (Some(account), Some(app)) = (account_of(&s.account), account_of(&s.app)) else {
            return text(400, "not an account and an app");
        };
        let (key, roots_version) = match app_sig_key(account, app) {
            Ok(found) => found,
            Err(why) => return text(403, why),
        };
        if let Err(why) = wire::check_session(
            &asked,
            &account_name(config.account),
            &domain,
            &head.chain_id,
            &key,
            now,
        ) {
            return text(403, why);
        }
        // The nonce is taken HERE, once. A statement seen again finds it taken.
        let token = random::<32>();
        let expires_ms = s.expires_ms.min(now + wire::MAX_SESSION_MS);
        let mut fresh;
        let mut crowded;
        subjective_tx! {
            let used = UsedTable::new();
            fresh = used.get_index_pk().get(&nonce_id).is_none();
            // AN ACCOUNT HAS AT MOST `MAX_APPS` APPS HERE. What it may run up is one figure for all of them
            // (`owed`), and a session may name any app: without this an account would have as many
            // allowances, and as many quotas, as it can think of names. The app's row is made HERE, with
            // its first session, so that no request of a session ever makes one.
            let usage = UsageTable::new();
            let known = usage.get_index_pk().get(&(account, app)).is_some();
            // (A NAME THAT IS DONE WITH GIVES ITS PLACE UP: `make_room`.)
            crowded = !known && apps_of(account) >= wire::MAX_APPS && !(fresh && make_room(&usage, account, now));
            if fresh && !crowded && !known {
                usage.put(&stored_usage(&Who { account, app }, now)).unwrap();
            }
            if fresh && !crowded {
                // (Kept for as long as the nonce could still be shown, and a second for its rounding.)
                used.put(&Used { id: nonce_id.clone(), exp_ms: now + wire::NONCE_MS + 2000 }).unwrap();
                // A FEW ROWS THAT ARE OVER GO WITH EACH ONE THAT COMES: the first by their end, never a walk.
                let over: Vec<Used> = used.get_index_by_exp().iter().take(SWEEP).take_while(|row| row.exp_ms <= now).collect();
                for row in over {
                    used.erase(&row.id);
                }
                // THIS ACCOUNT'S SESSIONS IN THIS APP: those that ended go; of the rest at most
                // `MAX_SESSIONS` stay with the new one, the oldest going first.
                let sessions = SessionTable::new();
                let mine: Vec<Session> = sessions
                    .get_index_by_account()
                    .range((account, app, 0u64, Checksum256::from([0u8; 32]))..)
                    .take_while(|row| row.account == account && row.app == app)
                    .take(MAX_SESSIONS * 2)
                    .collect();
                let mut spare = (mine.iter().filter(|row| row.exp_ms > now).count() + 1).saturating_sub(MAX_SESSIONS);
                for row in mine {
                    if row.exp_ms <= now {
                        sessions.erase(&row.id);
                    } else if spare > 0 {
                        sessions.erase(&row.id);
                        spare -= 1;
                    }
                }
                sessions.put(&Session { id: id_of(&token), account, app, exp_ms: expires_ms, made_ms: now, roots: roots_version }).unwrap();
            }
        }
        if !fresh {
            return text(403, NOT_FRESH);
        }
        if crowded {
            return text(
                403,
                &format!(
                    "{}: this account keeps things at this host under {} apps already, and a host takes no more for one account",
                    wire::state::TOO_MANY_APPS,
                    wire::MAX_APPS
                ),
            );
        }
        packed(&wire::SessionAnswer {
            token: token.to_vec(),
            expires_ms,
            block: head.block,
            roots_version,
        })
    }

    fn stored_ack(who: &Who) -> Option<wire::RootAck> {
        RootTable::read()
            .get_index_pk()
            .get(&(who.account, who.app))
            .and_then(|row| psio::from_pssz(&row.ack).ok())
    }

    /// THE ROOT AS A CLIENT IS HANDED IT (`GET /root`, `/stats`): the stored one, SIGNED BY THE KEY THAT SIGNS
    /// NOW. After a rotation of the host's key the stored signature is by a key that is on chain no more, and
    /// a client takes no root, and signs no new one, without the host's signature by the key on chain: so the
    /// host signs what it holds again, once, and keeps that. With the vault locked the stored one is answered
    /// as it is.
    fn current_ack(who: &Who) -> Option<wire::RootAck> {
        let ack = stored_ack(who)?;
        let Some(again) = vault::fresh_ack(vault::HOST, &ack) else {
            return Some(ack);
        };
        let (was, now_is) = (psio::to_pssz(&ack), psio::to_pssz(&again));
        subjective_tx! {
            let table = RootTable::new();
            // (Only over the very ack that was read: a root update that came between is newer than both.)
            if let Some(mut row) = table.get_index_pk().get(&(who.account, who.app)).filter(|row| row.ack == was) {
                row.ack = now_is.clone();
                table.put(&row).unwrap();
            }
        }
        Some(again)
    }

    fn serve_stats(who: &Who, now: u64) -> Option<HttpReply> {
        let config = config()?;
        let row = usage(who, now);
        let owes = owed_read(who, now);
        let ack = current_ack(who);
        let mine = my_row(config.account).unwrap_or_default();
        packed(&wire::Stats {
            account: account_name(who.account),
            app: account_name(who.app),
            bytes: row.bytes,
            blocks: row.blocks,
            files: ack.as_ref().map_or(0, |a| a.root.files),
            root: ack,
            storage_price: mine.storage_price,
            net_price: mine.net_price,
            cpu_price: mine.cpu_price,
            credit_limit: mine.credit_limit,
            period: row.period,
            bytes_in: row.bytes_in,
            bytes_out: row.bytes_out,
            requests: row.requests,
            byte_ms: row.byte_ms,
            block: head(now).map_or(0, |h| h.block),
            quota: config.quota,
            charge: wire::charge(row.byte_ms, moved(&row), mine.storage_price, mine.net_price),
            public_out: row.public_out,
            relay_bytes: row.relay_bytes,
            balance: owes.balance,
            grace: owes.grace,
            unlimited: owes.unlimited,
            owed: owes.owed,
        })
    }

    /// `GET /v1/account`: the account at this host (`wire::AccountUse`):
    /// all its apps together, and app by app ONLY WHAT THE SESSION'S OWN
    /// APP MAY KNOW: its own, or every app where the session is the Files
    /// app's (an app does not learn which other apps the person keeps
    /// things under, nor how much under each).
    fn serve_account(who: &Who, now: u64) -> Option<HttpReply> {
        let config = config()?;
        let mine = my_row(config.account).unwrap_or_default();
        let apps: Vec<AccountNumber> = UsageTable::read()
            .get_index_pk()
            .range((who.account, AccountNumber::new(0))..)
            .take_while(|r| r.account == who.account)
            .take(wire::MAX_APPS)
            .map(|r| r.app)
            .collect();
        let mut total = wire::UseTotal::default();
        let every = who.app == AccountNumber::new(wire::number_of(wire::FILES_APP).unwrap());
        let apps = apps
            .into_iter()
            .filter_map(|app| {
                let row = usage(
                    &Who {
                        account: who.account,
                        app,
                    },
                    now,
                );
                let charge =
                    wire::charge(row.byte_ms, moved(&row), mine.storage_price, mine.net_price);
                total.bytes = total.bytes.saturating_add(row.bytes);
                total.blocks = total.blocks.saturating_add(row.blocks);
                total.bytes_in = total.bytes_in.saturating_add(row.bytes_in);
                total.bytes_out = total.bytes_out.saturating_add(row.bytes_out);
                total.public_out = total.public_out.saturating_add(row.public_out);
                total.relay_bytes = total.relay_bytes.saturating_add(row.relay_bytes);
                total.requests = total.requests.saturating_add(row.requests);
                total.byte_ms = total.byte_ms.saturating_add(row.byte_ms);
                total.charge = total.charge.saturating_add(charge);
                (every || app == who.app).then(|| wire::AppUse {
                    app: account_name(app),
                    bytes: row.bytes,
                    blocks: row.blocks,
                    period: row.period,
                    bytes_in: row.bytes_in,
                    bytes_out: row.bytes_out,
                    public_out: row.public_out,
                    relay_bytes: row.relay_bytes,
                    requests: row.requests,
                    byte_ms: row.byte_ms,
                    charge,
                })
            })
            .collect();
        let owed = owed_read(who, now);
        packed(&wire::AccountUse {
            account: account_name(who.account),
            apps,
            total,
            storage_price: mine.storage_price,
            net_price: mine.net_price,
            quota: config.quota,
            owed: owed.owed,
            grace: owed.grace,
            balance: owed.balance,
            unlimited: owed.unlimited,
            block: head(now).map_or(0, |h| h.block),
        })
    }

    // ---- statements --------------------------------------------------------

    fn signed(mut statement: wire::Statement) -> Option<HttpReply> {
        statement.charge = wire::charge_of(&statement);
        let Some(host_signature) = vault::sign(vault::HOST, &vault::Statement::Month(&statement))
        else {
            return unready(LOCKED);
        };
        packed(&wire::SignedStatement {
            statement,
            host_signature,
        })
    }

    /// `GET /v1/statement[?period=YYYYMM]`: the month asked for (the
    /// present one where none is), signed by the host key.
    fn serve_statement(request: &HttpRequest, who: &Who, now: u64) -> Option<HttpReply> {
        let Some(config) = config() else {
            return unready(NOT_SET_UP);
        };
        let Some(domain) = domain_of(request) else {
            return text(400, "not a domain of x-files");
        };
        // (A month that ended since the account last asked anything is written down first.)
        subjective_tx! {
            let row = touch(who, now);
            UsageTable::new().put(&row).unwrap();
        }
        let present = period_of(now);
        let period = match request.query().get("period") {
            None => present,
            Some(asked) => match asked.parse::<u32>() {
                Ok(period) if period <= present => period,
                _ => {
                    return text(
                        400,
                        "period is year * 100 + month, not after the present month",
                    )
                }
            },
        };
        let base = wire::Statement {
            host: account_name(config.account),
            domain,
            account: account_name(who.account),
            app: account_name(who.app),
            period,
            time_ms: now,
            ..Default::default()
        };
        if period == present {
            let row = usage(who, now);
            let prices = my_row(config.account).unwrap_or_default();
            let root = stored_ack(who);
            return signed(wire::Statement {
                closed: false,
                bytes: row.bytes,
                blocks: row.blocks,
                byte_ms: row.byte_ms,
                bytes_in: row.bytes_in,
                bytes_out: row.bytes_out,
                public_out: row.public_out,
                relay_bytes: row.relay_bytes,
                requests: row.requests,
                storage_price: prices.storage_price,
                net_price: prices.net_price,
                cpu_price: prices.cpu_price,
                block: head(now).map_or(0, |h| h.block),
                root_sequence: root.as_ref().map_or(0, |a| a.root.sequence),
                root_hash: root.as_ref().map_or(Vec::new(), |a| {
                    wire::sha256(&psio::to_pssz(&a.root)).to_vec()
                }),
                grace: owed(&row).grace,
                balance: owed(&row).balance,
                unlimited: owed(&row).unlimited,
                owed: owed(&row).owed,
                ..base
            });
        }
        let Some(row) = PeriodTable::read()
            .get_index_pk()
            .get(&(who.account, who.app, period))
        else {
            return text(404, "nothing of yours was kept here in that month");
        };
        signed(wire::Statement {
            closed: true,
            bytes: row.bytes,
            blocks: row.blocks,
            byte_ms: row.byte_ms,
            bytes_in: row.bytes_in,
            bytes_out: row.bytes_out,
            public_out: row.public_out,
            relay_bytes: row.relay_bytes,
            requests: row.requests,
            storage_price: row.storage_price,
            net_price: row.net_price,
            cpu_price: row.cpu_price,
            block: row.block,
            root_sequence: row.root_sequence,
            root_hash: row.root_hash,
            grace: row.grace,
            ..base
        })
    }

    fn serve_statements(who: &Who, now: u64) -> Option<HttpReply> {
        subjective_tx! {
            let row = touch(who, now);
            UsageTable::new().put(&row).unwrap();
        }
        let mut periods: Vec<u32> = PeriodTable::read()
            .get_index_pk()
            .range((who.account, who.app, 0)..=(who.account, who.app, u32::MAX))
            .map(|row| row.period)
            .collect();
        periods.push(period_of(now));
        packed(&wire::Periods { periods })
    }

    // ---- the relay ---------------------------------------------------------

    /// `GET /v1/ice`: the host's relay, and a credential for it that ends
    /// in an hour. ONE SOURCE of such servers for a client, never the only
    /// one: a client adds these to whatever else the person configured.
    fn serve_ice(who: &Who, now: u64) -> Option<HttpReply> {
        let urls = config().map(|c| c.relay_urls).unwrap_or_default();
        if urls.is_empty() {
            return refused(404, wire::state::NO_RELAY, "this host runs no relay");
        }
        // (The vault locked, or open with no secret for the relay: no credential is made, and which of the two
        // is said.)
        match vault::mac_sha1(vault::RELAY, b"") {
            Err(_) => return unready(LOCKED),
            Ok(None) => return unready(NO_RELAY_SECRET),
            Ok(Some(_)) => {}
        }
        let owes = owed_read(who, now);
        if owes.over() {
            return over_allowance(owes);
        }
        let mut often;
        subjective_tx! {
            let table = IceTable::new();
            let mut given = table.get_index_pk().get(&(who.account, who.app)).unwrap_or(IceGiven { account: who.account, app: who.app, from_ms: now, count: 0 });
            if now.saturating_sub(given.from_ms) >= 3_600_000 {
                given.from_ms = now;
                given.count = 0;
            }
            often = given.count >= wire::ICE_PER_HOUR;
            if !often {
                given.count += 1;
                table.put(&given).unwrap();
            }
        }
        if often {
            let mut reply = refused(
                429,
                wire::state::TOO_OFTEN,
                "asked for relay credentials too often: the last ones are still good",
            )?;
            reply.headers.push(HttpHeader::new("Retry-After", "600"));
            return Some(reply);
        }
        let expires_ms = now + wire::ICE_MS;
        let username = wire::ice_username(
            expires_ms,
            &account_name(who.account),
            &account_name(who.app),
        );
        let credential = match vault::mac_sha1(vault::RELAY, username.as_bytes()) {
            Ok(Some(mac)) => wire::ice_credential_of(&mac),
            Ok(None) => return unready(NO_RELAY_SECRET),
            Err(_) => return unready(LOCKED),
        };
        packed(&wire::Ice {
            urls,
            username,
            credential,
            expires_ms: expires_ms / 1000 * 1000,
            refresh_ms: wire::ICE_REFRESH_MS,
        })
    }

    // ---- who may read a file, and reading it ---------------------------------

    /// `POST /v1/permission` (`wire::Permit`).
    /// The account's key in the app, the chain and this host's names: what a signed order is checked against.
    fn order_checks(
        request: &HttpRequest,
        who: &Who,
        now: u64,
    ) -> Result<(String, String, [u8; 32], [u8; 33]), Option<HttpReply>> {
        let config = config().ok_or_else(|| unready(NOT_SET_UP))?;
        let head = head(now).map_err(unready)?;
        let domain = domain_of(request).ok_or_else(|| text(400, "not a domain of x-files"))?;
        let (key, _) = app_sig_key(who.account, who.app).map_err(|why| text(403, why))?;
        Ok((account_name(config.account), domain, head.chain_id, key))
    }

    fn serve_permission(request: &HttpRequest, who: &Who, now: u64) -> Option<HttpReply> {
        // ONLY THE ACCOUNT'S SIGNED ORDER changes who may read: a session alone (what a page holds) does not.
        let Ok(signed) = psio::from_pssz::<wire::SignedPermit>(&request.body) else {
            return text(400, "not a signed permission");
        };
        let (me, domain, chain_id, key) = match order_checks(request, who, now) {
            Ok(checks) => checks,
            Err(reply) => return reply,
        };
        let o = &signed.order;
        if let Err(why) = wire::check_order(
            (&o.account, &o.app, &o.host, &o.domain),
            &me,
            &domain,
            &account_name(who.account),
            &account_name(who.app),
            &chain_id,
            &key,
            wire::context::PERMIT,
            &wire::permit_digest(o),
            &signed.signature,
        ) {
            return text(403, why);
        }
        if o.time_ms.abs_diff(now) > wire::CLOCK_SKEW_MS {
            return text(403, "this order was signed too long ago");
        }
        let ask = signed.order.permit;
        if ask.cids.len() > wire::live::ORDER_IDS {
            return text(413, "at most 2,048 at a time");
        }
        if !wire::read::known(ask.read) {
            return text(
                400,
                "who may read is 1 (anyone), 2 (anyone signed in) or 3 (a list)",
            );
        }
        if ask.readers.len() > wire::read::MAX_READERS
            || (ask.read != wire::read::LIST && !ask.readers.is_empty())
        {
            return text(
                400,
                "a list is at most 64 accounts, and only the list level has one",
            );
        }
        let mut readers = Vec::new();
        for name in &ask.readers {
            let Some(account) = account_of(name) else {
                return text(400, "not an account");
            };
            if account != who.account && !readers.contains(&account) {
                readers.push(account);
            }
        }
        let (sequence, time_ms) = (signed.order.sequence, signed.order.time_ms);
        let mut blocks: u32;
        let mut stale;
        let mut old;
        let mut not_live;
        subjective_tx! {
            blocks = 0;
            stale = false;
            old = false;
            // A PERMISSION IS FOR A BLOCK A ROOT NAMES: one that was stored and not adopted goes by itself
            // when its time passes, and nobody is let read what nothing keeps.
            not_live = ask.cids.iter().filter_map(|cid| wire::cid_parts(cid)).any(|(_, digest)| PinTable::read().get_index_pk().get(&(who.account, who.app, Checksum256::from(digest))).is_some_and(|pin| !pin.is_live()));
            // The root the order was signed at is still the root, and no later order was taken: an order is
            // taken once, in the order it was signed, and one played again changes nothing.
            let at = RootTable::new().get_index_pk().get(&(who.account, who.app)).and_then(|row| psio::from_pssz::<wire::RootAck>(&row.ack).ok()).map_or(0, |ack| ack.root.sequence);
            let seen = PermitSeenTable::new();
            if not_live {
                // (Refused below, whole: nothing of the order is taken.)
            } else if at != sequence {
                stale = true;
            } else if seen.get_index_pk().get(&(who.account, who.app)).is_some_and(|last| time_ms <= last.time_ms) {
                old = true;
            } else {
                seen.put(&PermitSeen { account: who.account, app: who.app, time_ms }).unwrap();
                let pins = PinTable::new();
                for cid in &ask.cids {
                    let Some((_, digest)) = wire::cid_parts(cid) else { continue };
                    if let Some(mut pin) = pins.get_index_pk().get(&(who.account, who.app, Checksum256::from(digest))) {
                        pin.read = ask.read;
                        pin.readers = readers.clone();
                        pins.put(&pin.kept()).unwrap();
                        blocks += 1;
                    }
                }
            }
        }
        if not_live {
            return refused(422, wire::state::NOT_LIVE, "a permission is for a block a root of yours names: adopt it with a root update first");
        }
        if stale {
            return text(409, "the root moved since this was signed: read it again");
        }
        if old {
            return text(
                409,
                "a permission signed later was already taken: sign again",
            );
        }
        packed(&wire::Permitted { blocks })
    }

    /// What a read by this door is answered with, beside the bytes: a browser
    /// never runs it, whatever it is, and any page may show it.
    fn read_headers(cid: &str, public: bool) -> Vec<HttpHeader> {
        let mut headers: Vec<HttpHeader> = cors()
            .into_iter()
            .filter(|h| !h.matches("Cache-Control"))
            .collect();
        // (What not everyone may read is kept by the reader's own browser and by nothing between.)
        headers.push(HttpHeader::new(
            "Cache-Control",
            if public {
                "public, max-age=3600"
            } else {
                "private, max-age=3600"
            },
        ));
        headers.push(HttpHeader::new("Referrer-Policy", "no-referrer"));
        headers.push(HttpHeader::new("ETag", &format!("\"{cid}\"")));
        headers.push(HttpHeader::new("X-Content-Type-Options", "nosniff"));
        headers.push(HttpHeader::new(
            "Content-Security-Policy",
            "sandbox; default-src 'none'",
        ));
        headers.push(HttpHeader::new(
            "Cross-Origin-Resource-Policy",
            "cross-origin",
        ));
        headers
    }

    /// `GET /v1/read/<account>/<app>/<content id>[?type=<content type>]`:
    /// a block, or a whole file by its top block, of an account's, FOR
    /// WHOEVER ITS OWNER LETS READ IT (`wire::read`): anyone; anyone
    /// signed in here; the accounts on its list. With `Range`, the bytes
    /// asked for, as far as the block they begin in goes (a reader asks
    /// again from where that ended, as players do).
    ///
    /// WHO PAYS (`wire::read::pays`). The owner's own read: the owner.
    /// Anybody else who is signed in: THE READER, at every level, a public
    /// file included (`bytes_out`, the reader's allowance; when that is
    /// used, 429, and the owner is not charged instead). A PUBLIC file
    /// read with no session: THE OWNER (`public_out`, the owner's
    /// allowance; when that is used, 429): the owner accepted it by
    /// marking the file public.
    fn serve_read(request: &HttpRequest, rest: &str, now: u64) -> Option<HttpReply> {
        if request.method != "GET" {
            return text(405, "GET /v1/read/<account>/<app>/<content id>");
        }
        let mut names = rest.split('/');
        let (Some(account), Some(app), Some(id), None) = (
            names.next().and_then(account_of),
            names.next().and_then(account_of),
            names.next(),
            names.next(),
        ) else {
            return text(404, "GET /v1/read/<account>/<app>/<content id>");
        };
        if request.query().contains_key("t") {
            return refused(
                400,
                wire::state::UNKNOWN_FEATURE,
                "this host does not serve reader tickets",
            );
        }
        let owner = Who { account, app };
        let Some((codec, digest)) = wire::cid_from_text(id).and_then(|cid| wire::cid_parts(&cid))
        else {
            return text(400, "not a content id this host stores");
        };
        let kept = |digest: &[u8; 32]| {
            PinTable::read().get_index_pk().get(&(
                owner.account,
                owner.app,
                Checksum256::from(*digest),
            ))
        };
        let reader = bearer(request, now);
        let own = reader == Some(owner);
        // WHO MAY: by the permission of the block asked for. What is not there and what the reader may not read
        // are answered alike, so that nobody learns from this door what an account keeps.
        let top = kept(&digest);
        let level = top.as_ref().map_or(wire::read::LIST, |pin| pin.read);
        let may = top.as_ref().is_some_and(|pin| {
            own || match (level, &reader) {
                (wire::read::PUBLIC, _) => true,
                (wire::read::SIGNED_IN, reader) => reader.is_some(),
                (_, Some(reader)) => {
                    reader.app == owner.app && pin.readers.contains(&reader.account)
                }
                (_, None) => false,
            }
        });
        let Some(top) = top.filter(|_| may) else {
            return match reader {
                None => refused(
                    401,
                    wire::state::SIGN_IN,
                    "sign in at this host to read this",
                ),
                Some(_) => refused(
                    404,
                    wire::state::NOT_LISTED,
                    "no file of that id here that you may read",
                ),
            };
        };
        // The blocks the bytes are in, in order: the block itself, or those its top block names.
        let mut parts: Vec<([u8; 32], u64)> = Vec::new();
        if codec == wire::CODEC_RAW {
            parts.push((digest, top.size as u64));
        } else {
            let Some(links) = files::read(&digest).and_then(|node| wire::file_links(&node)) else {
                return text(404, "not a file");
            };
            for link in links {
                let Some((wire::CODEC_RAW, leaf)) = wire::cid_parts(&link) else {
                    return text(
                        501,
                        "a file of more than 1,024 blocks is read block by block",
                    );
                };
                // (Its parts are the owner's own blocks: read through the file, by the file's permission.)
                let Some(pin) = kept(&leaf) else {
                    return text(404, "a part of this file is not kept here");
                };
                parts.push((leaf, pin.size as u64));
            }
        }
        let whole: u64 = parts.iter().map(|p| p.1).sum();
        let range = match wire::range_of(request.get_header("range"), whole) {
            Ok(range) => range,
            Err(()) => return unsatisfiable(whole),
        };
        if range.is_none() && parts.len() > 1 {
            // One answer is the bytes of one block.
            let mut reply = text(400, "this file is kept in parts: ask for it with Range")?;
            reply
                .headers
                .push(HttpHeader::new("Accept-Ranges", "bytes"));
            reply
                .headers
                .push(HttpHeader::new("X-Files-Size", &whole.to_string()));
            return Some(reply);
        }
        let (from, wanted) = range.unwrap_or((0, whole));
        // The block `from` is in, and how far into it.
        let (mut start, mut found) = (0u64, None);
        for (digest, size) in &parts {
            if from < start + size || whole == 0 {
                found = Some((*digest, from - start, (*size - (from - start)).min(wanted)));
                break;
            }
            start += size;
        }
        let Some((block, at, length)) = found else {
            return unsatisfiable(whole);
        };
        // WHO PAYS (see above).
        let (counted, by_reader) = match (wire::read::pays(level, reader.is_some()), reader) {
            _ if own => (owner, false),
            (Some(wire::read::Pays::Reader), Some(reader)) => (reader, true),
            (Some(wire::read::Pays::Owner), _) => (owner, false),
            // (Nobody to charge: not served. `may` above lets no such request this far.)
            _ => {
                return refused(
                    401,
                    wire::state::SIGN_IN,
                    "sign in at this host to read this",
                )
            }
        };
        let (mut over, mut owes): (bool, Owed);
        subjective_tx! {
            let mut row = touch(&counted, now);
            owes = owed(&row);
                over = owes.over();
            if !over {
                row.requests += 1;
                if own || by_reader {
                    row.bytes_out += length;
                } else {
                    row.public_out += length;
                }
            }
            UsageTable::new().put(&row).unwrap();
        }
        if over {
            // THE FIGURES ARE THE PAYER'S OWN, and told to nobody else: whoever reads somebody's public file
            // with no session is told that it cannot be read now, and nothing of its owner's money.
            return if own || by_reader {
                over_allowance(owes)
            } else {
                refused(
                    429,
                    wire::state::OVER_ALLOWANCE,
                    "this file cannot be read here now: its owner has used more at this host than is paid for",
                )
            };
        }
        send(
            &block,
            at,
            length,
            from,
            whole,
            range.is_some(),
            wire::public_type(request.query().get("type").map(String::as_str)),
            read_headers(id, level == wire::read::PUBLIC),
        )
    }

    /// THE FILES OF BLOCKS NOBODY PINS GO, each in the steps of `wire::keep`: marked where no pin is left
    /// (a pin taken meanwhile stops it here), then the file, then the row. A node that stops in the middle
    /// leaves a mark, or a file with no pin: either way the block's `ToFree` row, which the next request of
    /// anybody goes on from (`free_left`). Never a lost file, and no space lost for longer than that.
    fn retire(digests: &[[u8; 32]], now: u64) {
        for digest in digests {
            let id = Checksum256::from(*digest);
            let mut mine;
            subjective_tx! {
                let blocks = BlockTable::new();
                let row = blocks.get_index_pk().get(&id);
                // (No row: another request removed the file already, row and all. Nothing is left to do, and
                // nothing is counted twice.)
                let marked = row.as_ref().and_then(|r| wire::keep::begin(Some(wire::keep::Kept { pins: r.pins, removing_ms: r.removing_ms }), now));
                mine = marked.is_some();
                // (Gone, or pinned again meanwhile: it is not to go.)
                if row.as_ref().is_none_or(|r| r.pins > 0) {
                    ToFreeTable::new().erase(&id);
                }
                if let Some(marked) = marked {
                    blocks.put(&Stored { digest: id.clone(), pins: marked.pins, size: row.map_or(0, |r| r.size), removing_ms: marked.removing_ms }).unwrap();
                }
            }
            if mine {
                remove_marked(digest, now);
            }
        }
    }

    /// The file of a block this request marked at `mine`, then its row.
    fn remove_marked(digest: &[u8; 32], mine: u64) {
        let id = Checksum256::from(*digest);
        files::remove(digest);
        subjective_tx! {
            let blocks = BlockTable::new();
            let row = blocks.get_index_pk().get(&id);
            if wire::keep::end(row.as_ref().map(|r| wire::keep::Kept { pins: r.pins, removing_ms: r.removing_ms }), mine) {
                blocks.erase(&id);
                ToFreeTable::new().erase(&id);
                let size = row.map_or(0, |r| r.size as u64);
                disk(|d| {
                    d.files = d.files.saturating_sub(1);
                    d.file_bytes = d.file_bytes.saturating_sub(size);
                });
            }
        }
    }

    fn serve_block(request: &HttpRequest, who: &Who, id: &str, now: u64) -> Option<HttpReply> {
        let Some(cid) = wire::cid_from_text(id) else {
            return text(400, "not a content id this host stores");
        };
        let (codec, digest) = wire::cid_parts(&cid)?;
        let key = (who.account, who.app, Checksum256::from(digest));
        if request.method == "GET" {
            // ONLY THE ACCOUNT THAT STORED IT, in the app it stored it in.
            let Some(pin) = PinTable::read().get_index_pk().get(&key) else {
                return text(404, "no such block of yours");
            };
            let whole = pin.size as u64;
            let range = match wire::range_of(request.get_header("range"), whole) {
                Ok(range) => range,
                Err(()) => return unsatisfiable(whole),
            };
            let (from, length) = range.unwrap_or((0, whole));
            let (mut over, mut owes): (bool, Owed);
            subjective_tx! {
                let mut row = touch(who, now);
                owes = owed(&row);
                over = owes.over();
                if !over {
                    row.requests += 1;
                    row.bytes_out += length;
                }
                UsageTable::new().put(&row).unwrap();
            }
            if over {
                return over_allowance(owes);
            }
            return send(
                &digest,
                from,
                length,
                from,
                whole,
                range.is_some(),
                "application/octet-stream",
                cors(),
            );
        }
        if request.method != "POST" {
            return text(405, "GET or POST /block/<content id>");
        }
        if request.body.len() > wire::MAX_BLOCK {
            return text(
                413,
                "a block is at most 1 MiB: a larger file is stored in parts",
            );
        }
        if wire::sha256(&request.body) != digest {
            return text(400, "the bytes do not match the content id");
        }
        let size = request.body.len() as u32;
        let quota = config().map_or(DEFAULT_QUOTA, |c| c.quota);
        // THE SAME BOUND AS READS: nothing is taken in for an account that owes more than it has paid in advance
        // and than this host lets it run up. A block it keeps already is refused like a new one: sending it
        // again is traffic the host carries, and it was counted and never refused.
        let owes = owed_read(who, now);
        if owes.over() {
            return over_allowance(owes);
        }
        let id = Checksum256::from(digest);
        let busy = || {
            let mut reply = text(
                503,
                "this block is being removed here just now: store it again in a second",
            )?;
            reply.headers.push(HttpHeader::new("Retry-After", "1"));
            Some(reply)
        };
        // ITS FILE IS BEING REMOVED (`wire::keep`): wait. A removal that never ended (the node stopped in the
        // middle) is ended here, by one request only.
        if let Some(row) = BlockTable::read()
            .get_index_pk()
            .get(&id)
            .filter(|row| row.removing_ms != 0)
        {
            if now.saturating_sub(row.removing_ms) < REMOVING_MS {
                return busy();
            }
            let mut mine;
            subjective_tx! {
                let blocks = BlockTable::new();
                let taken = wire::keep::take_over(blocks.get_index_pk().get(&id).map(|r| wire::keep::Kept { pins: r.pins, removing_ms: r.removing_ms }), row.removing_ms, now);
                mine = taken.is_some();
                if let Some(taken) = taken {
                    blocks.put(&Stored { digest: id.clone(), pins: taken.pins, size: row.size, removing_ms: taken.removing_ms }).unwrap();
                }
            }
            if !mine {
                return busy();
            }
            remove_marked(&digest, now);
        }
        let mut answer;
        let mut stored = wire::StoredBlock::default();
        let window = window_ms();
        // The file first: a block whose row says it is here is here.
        if !files::store(&digest, &request.body) {
            return text(500, "could not store the block");
        }
        subjective_tx! {
            let pins = PinTable::new();
            let mut row = touch(who, now);
            row.requests += 1;
            row.bytes_in += size as u64;
            let blocks = BlockTable::new();
            let kept = blocks.get_index_pk().get(&id).map(|r| wire::keep::Kept { pins: r.pins, removing_ms: r.removing_ms });
            let is_new = kept.is_none();
            if let Some(mut pin) = pins.get_index_pk().get(&key) {
                answer = (200, "stored already");
                // STORED AGAIN BEFORE ITS TIME: its time is counted anew. (A live block has none.)
                if !pin.is_live() {
                    pin.due_ms = now + window;
                    pin = pin.kept();
                    pins.put(&pin).unwrap();
                }
                stored = wire::StoredBlock { live: pin.is_live(), free_at_ms: pin.free_at_ms() };
            } else if row.bytes + size as u64 > quota {
                answer = (507, "this would be more than this host keeps for one account");
            } else if let Some(kept) = wire::keep::pin(kept) {
                answer = (201, "stored");
                pins.put(&Pin { account: who.account, app: who.app, digest: digest.into(), codec, size, read: wire::read::LIST, readers: Vec::new(), stored_ms: now, due_ms: now + window, open: 2 }.kept()).unwrap();
                stored = wire::StoredBlock { live: false, free_at_ms: now + window };
                blocks.put(&Stored { digest: id.clone(), pins: kept.pins, size, removing_ms: 0 }).unwrap();
                disk(|d| {
                    if is_new {
                        d.files += 1;
                        d.file_bytes += size as u64;
                    }
                    d.pins += 1;
                    d.pin_bytes += size as u64;
                });
                row.bytes += size as u64;
                row.blocks += 1;
            } else {
                // (A removal began between the look above and here.)
                answer = (503, "");
            }
            UsageTable::new().put(&row).unwrap();
        }
        match answer.0 {
            503 => return busy(),
            // (The file written above is nobody's, unless somebody else pins the block.)
            507 => retire(&[digest], now),
            // THE FILE IS LOOKED FOR AGAIN, now that the pin is there: a removal that had ended between the
            // write above and the pin took it, and none can begin while the pin is held.
            _ => {
                if files::size(&files::name('b', &digest)).is_none()
                    && !files::store(&digest, &request.body)
                {
                    return text(500, "could not store the block");
                }
            }
        }
        if answer.0 > 201 {
            return text(answer.0, answer.1);
        }
        packed(&stored).map(|mut reply| {
            reply.status = answer.0;
            reply
        })
    }

    fn serve_blocks(request: &HttpRequest, who: &Who, now: u64) -> Option<HttpReply> {
        let after = match request.query().get("after") {
            None => None,
            Some(id) => match wire::cid_from_text(id).and_then(|cid| wire::cid_parts(&cid)) {
                Some((_, digest)) => Some(digest),
                None => return text(400, "not a content id"),
            },
        };
        use std::ops::Bound::{Excluded, Included};
        let lower = match after {
            None => Included((who.account, who.app, Checksum256::from([0u8; 32]))),
            Some(digest) => Excluded((who.account, who.app, Checksum256::from(digest))),
        };
        let upper = Included((who.account, who.app, Checksum256::from([0xffu8; 32])));
        let mut list = wire::BlockList {
            now_ms: now,
            ..Default::default()
        };
        for pin in PinTable::read().get_index_pk().range((lower, upper)) {
            if list.blocks.len() == wire::LIST_PAGE {
                list.more = true;
                break;
            }
            list.blocks.push(wire::BlockRef {
                cid: wire::cid_bytes(pin.codec, &crate::digest_of(&pin.digest)),
                size: pin.size,
                read: pin.read,
                readers: pin.readers.len() as u32,
                stored_ms: pin.stored_ms,
                // (No outbox here yet: nothing is held by a permission.)
                live: pin.is_live(),
                free_at_ms: pin.free_at_ms(),
            });
        }
        packed(&list)
    }

    fn serve_root(request: &HttpRequest, who: &Who, now: u64) -> Option<HttpReply> {
        if request.method == "GET" {
            return match current_ack(who) {
                Some(ack) => Some(HttpReply {
                    status: 200,
                    contentType: "application/octet-stream".into(),
                    body: psio::to_pssz(&ack).into(),
                    headers: cors(),
                }),
                None => text(404, "no root yet"),
            };
        }
        if request.method != "POST" {
            return text(405, "GET or POST /root");
        }
        let Ok(order) = psio::from_pssz::<wire::RootOrder>(&request.body) else {
            return text(400, "not a root update");
        };
        let Some(config) = config() else {
            return unready(NOT_SET_UP);
        };
        let head = match head(now) {
            Ok(head) => head,
            Err(why) => return unready(why),
        };
        let Some(domain) = domain_of(request) else {
            return text(400, "not a domain of x-files");
        };
        let (key, _) = match app_sig_key(who.account, who.app) {
            Ok(found) => found,
            Err(why) => return text(403, why),
        };
        let (adopt, release) = match wire::live::lists(&order) {
            Ok(lists) => lists,
            Err((413, word)) => return refused(413, word, "at most 2,048 blocks are adopted and released in one root update: a larger change is several, each a root of its own"),
            Err(_) => return text(400, "the update's lists are not ones: each a content id, each once, and the two the root signs"),
        };
        // WHO MAY READ WHAT THE ORDER ADOPTS (`share`), for each adopted block in its order: the owner alone
        // where the order says nothing.
        let Ok(shared) = wire::live::shares(&order) else {
            return text(400, "the update's read levels are not ones: 1 (anyone), 2 (anyone signed in) or 3 with a list of 1 to 64 accounts, each for blocks the update adopts, each block once");
        };
        let mut lists = Vec::with_capacity(order.share.len());
        for share in &order.share {
            let mut readers = Vec::new();
            for name in &share.readers {
                let Some(account) = account_of(name) else {
                    return text(400, "not an account");
                };
                if account != who.account && !readers.contains(&account) {
                    readers.push(account);
                }
            }
            lists.push((share.read, readers));
        }
        let levels: Vec<(u8, Vec<AccountNumber>)> = shared
            .iter()
            .map(|at| at.map_or((wire::read::LIST, Vec::new()), |at| lists[at].clone()))
            .collect();
        if vault::locked() {
            return unready(LOCKED);
        }
        // (What the account owes, for an order that pins by id: the bound of `POST /block`.)
        let owes = owed_read(who, now);
        let mut taken;
        let host_name = account_name(config.account);
        let owner_name = account_name(who.account);
        let app_name = account_name(who.app);
        subjective_tx! {
            let table = RootTable::new();
            let last = table.get_index_pk().get(&(who.account, who.app)).and_then(|row| psio::from_pssz::<wire::RootAck>(&row.ack).ok());
            taken = match wire::check_root(&order, last.as_ref().map(|a| &a.root), &host_name, &domain, &owner_name, &app_name, &head.chain_id, &key) {
                Err(why) => Taken::Stale(why),
                Ok(()) => {
                    // (Blocks whose time passed go first: an update cannot adopt one of them.)
                    let mut row = touch(who, now);
                    let taken = take_order(who, now, &order, &adopt, &levels, &release, &mut row, &table, &owes);
                    UsageTable::new().put(&row).unwrap();
                    taken
                }
            };
        }
        match taken {
            Taken::Ack(ack) => packed(&*ack),
            Taken::Stale(why) => text(409, why),
            Taken::NotStored(cids) => {
                let mut reply = packed(&wire::live::Missing { cids })?;
                reply.status = 422;
                reply.headers.push(HttpHeader::new("X-Files-State", wire::state::NOT_STORED));
                Some(reply)
            }
            Taken::NotLive => refused(422, wire::state::NOT_LIVE, "the update releases a block that is not one of your live blocks here: read what this host keeps for you and sign again"),
            Taken::Mismatch(why) => refused(422, wire::state::MISMATCH, why),
            Taken::Full => text(507, "this would be more than this host keeps for one account"),
            Taken::Over => over_allowance(owes),
        }
    }

    /// What became of a root update.
    enum Taken {
        Ack(Box<wire::RootAck>),
        /// 409: not the next, not signed, or this node could not sign.
        Stale(&'static str),
        /// 422 `not-stored`, with the ids (at most `MISSING_NAMED`).
        NotStored(Vec<Vec<u8>>),
        NotLive,
        Mismatch(&'static str),
        /// 507: the blocks adopted by id would take the account over what this host keeps for one.
        Full,
        /// 429 `over-allowance`: the order pins by id, and the account has used more than it paid and may run up.
        Over,
    }

    /// How many pins of one block THAT HAVE A LIST OF READERS are looked at for one the asker is on.
    const COPY_LOOKS: usize = 64;

    /// A BLOCK THE ACCOUNT DID NOT SEND, ADOPTED BY ITS ID (the owner: "if
    /// the user asks you to pin a CID you already have that should count as
    /// an upload"; and: "you can only pin that which you have auth to
    /// read"): its size, if this host keeps it and SOME ACCOUNT'S PIN OF IT
    /// LETS THE ASKER READ IT TODAY, by the very rule of the read door
    /// (anybody; anybody signed in; on that pin's list, in that pin's app).
    /// None for every other id, kept here or not: the caller answers both as
    /// "not stored", and nobody learns by guessing ids what a host keeps.
    fn readable(pins: &PinTable, who: &Who, digest: &[u8; 32]) -> Option<u32> {
        let id = Checksum256::from(*digest);
        let none = AccountNumber::new(0);
        // (Pins that let nobody else read sort last and are not looked at: `by_digest`. A pin for anybody
        // is the first row; of pins with a list, the first `COPY_LOOKS` are looked at.)
        let may = pins
            .get_index_by_digest()
            .range((id.clone(), 0, none, none)..(id.clone(), 2, none, none))
            .take(COPY_LOOKS)
            .any(|pin| {
                // (`is_live` is a second guard: a pin that is not live is always kept with `open` 2
                // (`Pin::kept`) and so is not among these rows at all. No test can fail on this clause alone.)
                pin.is_live()
                    && match pin.read {
                        wire::read::PUBLIC | wire::read::SIGNED_IN => true,
                        _ => pin.app == who.app && pin.readers.contains(&who.account),
                    }
            });
        let kept = BlockTable::new()
            .get_index_pk()
            .get(&id)
            .filter(|row| row.removing_ms == 0)?;
        may.then_some(kept.size)
    }

    /// THE ORDER, WHOLE OR NOT AT ALL (INSIDE A WRITE; `row` is the account's usage, brought to now, which
    /// the caller puts). Everything is looked at first, the node signs, and only then is anything changed.
    /// A block the asker has no pin of is adopted only if it may read it here (`readable`); any other id,
    /// kept here by somebody or by nobody, has the one answer.
    #[allow(clippy::too_many_arguments)]
    fn take_order(
        who: &Who,
        now: u64,
        order: &wire::RootOrder,
        adopt: &[[u8; 32]],
        levels: &[(u8, Vec<AccountNumber>)],
        release: &[[u8; 32]],
        row: &mut Usage,
        roots: &RootTable,
        owes: &Owed,
    ) -> Taken {
        let pins = PinTable::new();
        let mine = |digest: &[u8; 32]| {
            pins.get_index_pk()
                .get(&(who.account, who.app, Checksum256::from(*digest)))
        };
        let mut adopting = Vec::with_capacity(adopt.len());
        // (Blocks of others that the account may read: pinned for it without their bytes being sent again.)
        let mut copying = Vec::new();
        let mut missing = Vec::new();
        for ((cid, digest), level) in order.adopt.iter().zip(adopt).zip(levels) {
            match mine(digest) {
                Some(pin) if !pin.is_live() => adopting.push((pin, level)),
                Some(_) => return Taken::Mismatch("the update adopts a block that is live already: read what this host keeps for you and sign again"),
                None => match (readable(&pins, who, digest), wire::cid_parts(cid)) {
                    (Some(size), Some((codec, _))) => copying.push((*digest, codec, size, level)),
                    _ if missing.len() < wire::live::MISSING_NAMED => missing.push(cid.clone()),
                    _ => {}
                },
            }
        }
        if !missing.is_empty() {
            return Taken::NotStored(missing);
        }
        // A COPY IS AN UPLOAD FOR THE ALLOWANCE TOO: an account that is over is refused a block it sends
        // (`POST /block`), and a block it pins by its id the same way. An order that only releases, or adopts
        // what the account itself sent, is never refused for it: an account can always keep less.
        if !copying.is_empty() && owes.over() {
            return Taken::Over;
        }
        let mut releasing = Vec::with_capacity(release.len());
        for digest in release {
            match mine(digest) {
                Some(pin) if pin.is_live() => releasing.push(pin),
                _ => return Taken::NotLive,
            }
        }
        // WHAT THE ROOT SAYS IT NAMES IS WHAT IS LIVE AFTERWARDS: the count and the set value.
        let mut set = [0u8; 32];
        if row.set.len() == 32 {
            set.copy_from_slice(&row.set);
        }
        for digest in adopt.iter().chain(release) {
            wire::live::toggle(&mut set, &wire::live::mark_of(digest));
        }
        let live = (row.live + (adopting.len() + copying.len()) as u64)
            .saturating_sub(releasing.len() as u64);
        if live != order.root.blocks || set[..] != order.root.set[..] {
            return Taken::Mismatch("after this update the blocks you keep live here would not be the ones the root says it names: read what this host keeps for you and sign again");
        }
        let root_is_live = match wire::cid_parts(&order.root.root) {
            None => live == 0,
            Some((_, digest)) => {
                adopt.contains(&digest)
                    || (!release.contains(&digest)
                        && mine(&digest).is_some_and(|pin| pin.is_live()))
            }
        };
        if !root_is_live {
            return Taken::Mismatch("the root's own block is not among the blocks it keeps live (an empty root keeps none)");
        }
        // A COPY IS THE ACCOUNT'S OWN STORAGE, counted and charged as if it had sent the bytes: within what this
        // host keeps for one account.
        let host_bytes = row
            .bytes
            .saturating_sub(releasing.iter().map(|pin| pin.size as u64).sum::<u64>())
            + copying
                .iter()
                .map(|(_, _, size, _)| *size as u64)
                .sum::<u64>();
        if !copying.is_empty() && host_bytes > config().map_or(DEFAULT_QUOTA, |c| c.quota) {
            return Taken::Full;
        }
        let Some(host_signature) = vault::sign(
            vault::HOST,
            &vault::Statement::RootAck {
                root: &order.root,
                signature: &order.signature,
                host_time_ms: now,
                host_bytes,
            },
        ) else {
            return Taken::Stale("this node could not sign");
        };
        let ack = wire::RootAck {
            root: order.root.clone(),
            signature: order.signature.clone(),
            host_time_ms: now,
            host_bytes,
            host_signature,
        };
        // WHO MAY READ IT IS SET AS IT IS ADOPTED, in this one write: a block is never named by a root and not
        // yet readable by those the account shares it with.
        for (mut pin, (read, readers)) in adopting {
            pin.due_ms = u64::MAX;
            pin.read = *read;
            pin.readers = readers.clone();
            pins.put(&pin.kept()).unwrap();
        }
        let blocks = BlockTable::new();
        for (digest, codec, size, (read, readers)) in copying {
            // THE COPY'S PIN IS ITS OWN: read by whom THIS order says (the owner alone, if it says nothing),
            // whatever the pin it was read through says now or later; the one file stays while this pin does.
            let id = Checksum256::from(digest);
            let kept = blocks.get_index_pk().get(&id).map(|r| wire::keep::Kept {
                pins: r.pins,
                removing_ms: r.removing_ms,
            });
            let kept = wire::keep::pin(kept).expect("looked at above, in this transaction");
            blocks
                .put(&Stored {
                    digest: id.clone(),
                    pins: kept.pins,
                    size,
                    removing_ms: 0,
                })
                .unwrap();
            pins.put(
                &Pin {
                    account: who.account,
                    app: who.app,
                    digest: id,
                    codec,
                    size,
                    read: *read,
                    readers: readers.clone(),
                    stored_ms: now,
                    due_ms: u64::MAX,
                    open: 2,
                }
                .kept(),
            )
            .unwrap();
            row.blocks += 1;
            disk(|d| {
                d.pins += 1;
                d.pin_bytes += size as u64;
            });
        }
        for pin in releasing {
            // (Its read level and its readers' list go with it.)
            pins.erase(&pin.pk());
            row.blocks = row.blocks.saturating_sub(1);
            unpin(&blocks, &pin.digest);
        }
        row.bytes = host_bytes;
        row.live = live;
        row.set = set.to_vec();
        row.requests += 1;
        roots
            .put(&RootRow {
                account: who.account,
                app: who.app,
                sequence: ack.root.sequence,
                ack: psio::to_pssz(&ack),
            })
            .unwrap();
        Taken::Ack(Box::new(ack))
    }

    #[action]
    fn serveSys(request: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        if get_sender() != X_HTTP {
            abort_message("Wrong sender");
        }
        if request.method == "OPTIONS" {
            // (A page's question whether it may ask. Of the operator's doors: no.)
            if OPERATOR.contains(&&*request.path()) {
                return Some(HttpReply {
                    status: 403,
                    contentType: "text/plain".into(),
                    body: Vec::new().into(),
                    headers: Vec::new(),
                });
            }
            return Some(HttpReply {
                status: 200,
                contentType: String::new(),
                body: Vec::new().into(),
                headers: cors(),
            });
        }
        // ONE REQUEST IN AN ENVELOPE (`wire::Enveloped`): answered as the request itself, the answer in an envelope.
        if request.path() == format!("{}/as", wire::PATH) {
            if request.method != "POST" {
                return text(405, "POST /v1/as");
            }
            let Ok(asked) = psio::from_pssz::<wire::Enveloped>(&request.body) else {
                return text(400, "not an enveloped request");
            };
            let door = asked.path.split('?').next().unwrap_or_default();
            if !asked.path.starts_with('/')
                || door == "/as"
                || !(asked.method == "GET" || asked.method == "POST")
                || !(asked.token.is_empty() || asked.token.len() == 32)
            {
                return text(400, "not a request of this version");
            }
            let mut headers = Vec::new();
            if !asked.token.is_empty() {
                headers.push(HttpHeader::new(
                    "authorization",
                    &format!("Bearer {}", wire::hex(&asked.token)),
                ));
            }
            if !asked.range.is_empty() {
                headers.push(HttpHeader::new("range", &asked.range));
            }
            if asked.json {
                headers.push(HttpHeader::new("accept", "application/json"));
            }
            let inner = HttpRequest {
                host: request.host.clone(),
                method: asked.method,
                target: format!("{}{}", wire::PATH, asked.path).into(),
                contentType: "application/octet-stream".into(),
                headers,
                body: asked.body.into(),
            };
            let Some(reply) = answer(inner, socket) else {
                return text(404, "not a door of this version");
            };
            let header = |name: &str| {
                reply
                    .headers
                    .iter()
                    .find(|h| h.name.eq_ignore_ascii_case(name))
                    .map(|h| String::from_utf8_lossy(h.value.as_ref()).to_string())
            };
            let size = header("Content-Range")
                .and_then(|range| range.rsplit('/').next().and_then(|n| n.parse().ok()));
            // (Where the node would send a stored block's bytes itself, they are read here: an envelope carries them.)
            let body = match header("X-Psibase-Send-File") {
                Some(sent) => match files::read_part(&sent) {
                    Some(bytes) => bytes,
                    None => return text(500, "could not read the block"),
                },
                None => reply.body.to_vec(),
            };
            let out = wire::EnvelopedAnswer {
                status: reply.status,
                state: header("X-Files-State").unwrap_or_default(),
                size,
                body,
            };
            return Some(HttpReply {
                status: 200,
                contentType: "application/octet-stream".into(),
                body: psio::to_pssz(&out).into(),
                headers: cors(),
            });
        }
        answer(request, socket)
    }

    /// Every door but the envelope's.
    fn answer(request: HttpRequest, socket: Option<i32>) -> Option<HttpReply> {
        let now = now_ms();
        // (What an earlier request left first: what this one frees is its own to remove, when it has answered.)
        free_left(now);
        free_due(now);
        let reply = answer_one(request, socket, now);
        // (The files of blocks whose last pin went in this request, after its writes.)
        let freed = FREED.with(|freed| std::mem::take(&mut *freed.borrow_mut()));
        if !freed.is_empty()
            && TestTable::read()
                .get_index_pk()
                .get(&())
                .is_some_and(|t| t.stop_before_free)
        {
            return reply;
        }
        retire(&freed, now);
        reply
    }

    /// THE HOST FREES BY ITSELF, AT ANY REQUEST: the first accounts (at most `SWEEP`) that have a block
    /// stored, never adopted, and past its time are brought to now (`touch`, which frees such blocks at
    /// their own times). There is no timer in this service: a host nobody asks anything clears nothing
    /// meanwhile, and charges nothing for it either.
    fn free_due(now: u64) {
        let none = AccountNumber::new(0);
        let all = AccountNumber::new(u64::MAX);
        let mut due: Vec<Who> = Vec::new();
        // (At most `DUE_LOOKS` rows are read, however many are due: one account with many due blocks goes
        // `FREE_AT_ONCE` a request, and no request reads more than this for it.)
        for pin in PinTable::read()
            .get_index_by_due()
            .range(
                (0, none, none, Checksum256::from([0u8; 32]))
                    ..=(now, all, all, Checksum256::from([0xffu8; 32])),
            )
            .take(DUE_LOOKS)
        {
            let who = Who {
                account: pin.account,
                app: pin.app,
            };
            if !due.contains(&who) {
                if due.len() == SWEEP {
                    break;
                }
                due.push(who);
            }
        }
        if due.is_empty() {
            return;
        }
        subjective_tx! {
            for who in &due {
                let row = touch(who, now);
                UsageTable::new().put(&row).unwrap();
            }
        }
    }

    /// How many due rows one request reads at most to find the accounts to bring to now.
    /// The bound changes how much one request reads, never what is freed or charged (rows past it are found
    /// by the next request, and each account is charged to its block's own time whenever it is found).
    /// Tried by `the_window_frees_what_was_never_adopted`: an app due after 65 rows of another is freed by
    /// the second request, and of ten apps due at once eight (`SWEEP`) go at the first.
    const DUE_LOOKS: usize = 64;

    /// FILES LEFT BY A REQUEST THAT DID NOT GET TO REMOVE THEM (the node stopped after the write that let a
    /// block's last pin go): the first few are removed here, at any request. A block pinned again is not to
    /// go; one whose removal was begun and not ended is taken over once that is old (`REMOVING_MS`).
    fn free_left(now: u64) {
        let left: Vec<Checksum256> = ToFreeTable::read()
            .get_index_pk()
            .iter()
            .take(SWEEP)
            .map(|row| row.digest)
            .collect();
        for id in left {
            let digest = crate::digest_of(&id);
            match BlockTable::read().get_index_pk().get(&id) {
                Some(row) if row.pins == 0 && row.removing_ms == 0 => retire(&[digest], now),
                Some(row) if row.pins == 0 => {
                    if now.saturating_sub(row.removing_ms) < REMOVING_MS {
                        continue;
                    }
                    let mut mine;
                    subjective_tx! {
                        let blocks = BlockTable::new();
                        let taken = wire::keep::take_over(blocks.get_index_pk().get(&id).map(|r| wire::keep::Kept { pins: r.pins, removing_ms: r.removing_ms }), row.removing_ms, now);
                        mine = taken.is_some();
                        if let Some(taken) = taken {
                            blocks.put(&Stored { digest: id.clone(), pins: taken.pins, size: row.size, removing_ms: taken.removing_ms }).unwrap();
                        }
                    }
                    if mine {
                        remove_marked(&digest, now);
                    }
                }
                // (Gone already, or pinned again.)
                _ => {
                    subjective_tx! {
                        ToFreeTable::new().erase(&id);
                    }
                }
            }
        }
    }

    fn answer_one(request: HttpRequest, socket: Option<i32>, now: u64) -> Option<HttpReply> {
        AS_JSON.with(|j| {
            j.set(
                request
                    .get_header("accept")
                    .is_some_and(|accept| accept.contains("application/json")),
            )
        });
        let whole = request.path().to_string();
        // THE NODE'S OWNER'S DOORS, with no version: they are not part of
        // what a host and a client say to each other.
        if OPERATOR.contains(&whole.as_str()) {
            if let Some(refusal) = not_the_operator(&request, socket) {
                return Some(refusal);
            }
            let reply = match whole.as_str() {
                "/config" => serve_config(&request),
                "/relay-usage" => serve_relay_usage(&request, now),
                _ => serve_grace(&request, now),
            };
            // (No page reads an answer of these doors.)
            return reply.map(|mut reply| {
                reply
                    .headers
                    .retain(|h| !h.name.to_ascii_lowercase().starts_with("access-control-"));
                reply
            });
        }
        // EVERYTHING ELSE IS UNDER /v1 (`wire::PATH`). A later version is
        // served beside it; what is not a door of this one is not answered
        // here at all.
        let Some(path) = whole.strip_prefix(wire::PATH) else {
            return None;
        };
        match path {
            // Tiny, never kept by anything between, nothing recorded.
            "/ping" => {
                return if request.method == "GET" {
                    text(200, "")
                } else {
                    text(405, "GET /v1/ping")
                }
            }
            "/whoami" => {
                return if request.method == "GET" {
                    serve_whoami(now)
                } else {
                    text(405, "GET /v1/whoami")
                }
            }
            "/challenge" => {
                return if request.method == "POST" {
                    serve_challenge(&request, now)
                } else {
                    text(405, "POST /v1/challenge")
                }
            }
            "/session" => {
                return if request.method == "POST" {
                    serve_session(&request, now)
                } else {
                    text(405, "POST /v1/session")
                }
            }
            _ if path.starts_with("/read/") => {
                return serve_read(&request, &path["/read/".len()..], now)
            }
            _ => {}
        }
        let known = [
            "/stats",
            "/account",
            "/blocks",
            "/root",
            "/permission",
            "/statement",
            "/statements",
            "/ice",
        ]
        .contains(&path)
            || path.starts_with("/block/");
        if !known {
            return None;
        }
        let Some(who) = bearer(&request, now) else {
            return text(
                401,
                "open a session first: POST /v1/challenge, then POST /v1/session",
            );
        };
        match path {
            "/stats" if request.method == "GET" => serve_stats(&who, now),
            "/account" if request.method == "GET" => serve_account(&who, now),
            "/blocks" if request.method == "GET" => serve_blocks(&request, &who, now),
            "/root" => serve_root(&request, &who, now),
            "/permission" if request.method == "POST" => serve_permission(&request, &who, now),
            "/statement" if request.method == "GET" => serve_statement(&request, &who, now),
            "/statements" if request.method == "GET" => serve_statements(&who, now),
            "/ice" if request.method == "GET" => serve_ice(&who, now),
            _ if path.starts_with("/block/") => {
                serve_block(&request, &who, &path["/block/".len()..], now)
            }
            _ => text(405, "not a way to ask this"),
        }
    }
}
