//! The chain's inbox and outbox, for THE COORDINATOR of an account's mail
//! and for nobody else (`packages/local/XFiles/XFILES.md`, "Inbox and
//! outbox", 7).
//!
//! EVERY CALL HERE, READS INCLUDED, IS TAKEN ONLY FROM HOME'S OWN PAGE
//! (the dock, which coordinates an account's mail), from this app's own
//! page, or from the person's own terminal. No other app's page or plugin
//! is answered: a slot says WHO WROTE TO WHOM, and a `notify` puts on the
//! chain for good that the person wrote to an account and spends their
//! money. An app sends through the dock (`dock.pass`), never through
//! this.
//!
//! A plugin's action names no service: the host stamps the calling
//! plugin's own. So no other app's plugin can add one of these actions
//! by itself either.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "mailbox";

/// A content id as the service keeps it: 36 bytes.
pub const ROOT_LEN: usize = 36;
/// The longest a slot lives: ninety days, in seconds.
pub const MAX_LIFE: u32 = 90 * 24 * 60 * 60;
/// The most slots one `clear` names, one `sweep` deletes, and the most links one `links` asks for.
pub const MAX_CLEAR: usize = 200;
pub const MAX_SWEEP: u32 = 64;
pub const MAX_LINKS: usize = 64;
/// The most slots `my_slots` gives, and THE MOST PAGES IT ASKS FOR: ten, whatever they hold (a page of
/// slots that have all expired is a page too).
pub const MAX_SLOTS: usize = 1000;
pub const MAX_PAGES: usize = 10;

/// A slot at the signed-in account: `from` has something for it under its outbox link.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Slot {
    pub from: String,
    /// Seconds since 1970.
    pub expires: u32,
}

/// An account's outbox link.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Link {
    pub account: String,
    /// The content id of its outbox directory, 36 bytes.
    pub root: Vec<u8>,
    /// The account of the host where it is pinned; empty: the chain's own
    /// Files. AS THE ACCOUNT SAID IT: nothing checked it. Verify the host
    /// against the registry before reaching it.
    pub at: String,
    /// The number of the block that wrote it: it only goes up.
    pub version: u32,
}

/// "I have handled everything under `from`'s link up to `version`."
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Handled {
    pub from: String,
    pub version: u32,
}

interface! {
    pub trait Api = "mailbox" {
        fn login(user: String, service: String, chain: String);

        // ---- reads ----
        /// The slots at the signed-in account that have not expired, by
        /// `from` (at most `MAX_SLOTS`, from at most `MAX_PAGES` pages
        /// asked for: a receiver with more, or with many expired and
        /// unswept, is given the first of them, and a `clear` takes
        /// expired ones away).
        fn my_slots() -> Vec<Slot>;
        /// When the signed-in account's own slot at `to` expires. None:
        /// it has none there (never sent, cleared by `to`, or expired):
        /// what is not yet acked needs a `notify` again.
        fn sent_slot(to: String) -> Option<u32>;
        /// `account`'s outbox link (empty: the signed-in account's own).
        /// None: it has none, or it is not this account's to read (only
        /// the account itself and one holding a slot from it are told).
        fn link(account: String) -> Option<Link>;
        /// The same for up to `MAX_LINKS` accounts: those that may be
        /// read and have one.
        fn links(accounts: Vec<String>) -> Vec<Link>;

        // ---- actions: each one transaction of the signed-in account; each answers its id ----
        /// The account's one outbox link (`at` empty: the chain's own
        /// Files). A `root` of 36 zero bytes deletes it. One a block.
        fn set_link(root: Vec<u8>, at: String) -> String;
        /// The account's one slot at `to`, until `expires` (seconds; at
        /// most ninety days ahead). Sent again it is renewed.
        fn notify(to: String, expires: u32) -> String;
        /// Deletes slots at the account: each only if its sender's link
        /// is at or below the version named. At most `MAX_CLEAR`.
        fn clear(entries: Vec<Handled>) -> String;
        /// Deletes up to `n` (at most `MAX_SWEEP`) expired slots, anybody's.
        fn sweep(n: u32) -> String;
    }
}
