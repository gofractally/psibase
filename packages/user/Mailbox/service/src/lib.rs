//! MAILBOX: the chain's inbox and outbox, which every account has
//! (`packages/local/XFiles/XFILES.md`, "Inbox and outbox", 7).
//!
//! The owner: "the chain itself hosts an inbox and outbox for every
//! user... it takes a single outbox IPFS link on chain and the user can
//! publish all of their outgoing messages... the inbox takes 1 slot per
//! sender small fee for on chain so not an issue."
//!
//! TWO TABLES AND NOTHING ELSE. `Link`: an account's ONE row, the content
//! id of its outbox directory and where that is pinned. `Slot`: ONE row
//! for a pair (to, from), which says only "look at my outbox link" and
//! when it expires. No ack, no sequence, no count of messages, no size,
//! no count of a sender's day, no setting and no fee is kept: any of
//! those would put how much two accounts write to each other into the
//! chain's history for good.
//!
//! EVERY ACTION IS TAKEN ONLY FROM THE ACCOUNT IT IS ABOUT: a row is an
//! account's because that account sent the transaction. No proof is
//! checked, so there is nothing to replay; nobody can write a row in
//! another's name.
//!
//! NO EVENTS. An event of `notify` or `clear` would hand the pair and
//! the time to whoever reads events.
//!
//! WHAT A SENDER PAYS is the ordinary cost of its own transaction and of
//! the rows it writes. This service has no price of its own and decides
//! nothing about billing: the chain bills and credits the account whose
//! transaction it is. A SLOT IS TWO ROWS (the row and its entry in the
//! index by expiry), BILLED AS 138 BYTES; a link is one row, billed as 110
//! (measured: the tests hold both figures).
//!
//! WHAT THE CHAIN GIVES FOR A DELETED ROW, AS IT BILLS TODAY (read:
//! `packages/system/VirtualServer/service`, the settlement): of the bytes
//! a transaction removes, as many as the sender of the transaction has
//! bytes paid for count as its own and join ITS RESERVED DISK (room it
//! may fill again at no cost); the rest go to the pool shared by all
//! accounts. NO TOKENS ARE PAID to anybody. So a receiver that clears
//! gets room, and a stranger with nothing stored who sweeps gets nothing
//! and pays for its transaction. (The owner's standing rule, "credit to
//! the deleter plus a share to everyone", is the rule intended; today's
//! chain gives the deleter room and not tokens.)
//!
//! SO EXPIRY HAS OWNERS WITH A REASON, and `sweep` is for what is left:
//! the SENDER's next `notify` to the same account replaces its expired
//! slot (the same rows, nothing added); the RECEIVER's `clear` also
//! deletes up to 8 expired slots at itself, which gives it room and keeps
//! its own list short; `sweep`, by anybody, takes the rest, and whoever
//! runs it does so for the network's sake.
//!
//! READS are the query service's (`mailbox+1`), default deny.

#![allow(non_snake_case)]

/// A content id as it is kept: version 1, 36 bytes.
pub const ROOT_LEN: usize = 36;
/// The longest a slot lives after the block that wrote it: ninety days, in seconds.
pub const MAX_LIFE: u32 = 90 * 24 * 60 * 60;
/// The most slots one `clear` names.
pub const MAX_CLEAR: usize = 200;
/// The most slots one `sweep` deletes.
pub const MAX_SWEEP: u32 = 64;
/// The most EXPIRED slots at the sender itself that one `clear` deletes
/// beside those it names, and the most of its slots it reads to find them.
pub const MAX_OWN_EXPIRED: usize = 8;
pub const MAX_OWN_READ: usize = 64;

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// THE OUTBOX: an account's one link. 56 bytes of fields.
    #[table(name = "LinkTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
    )]
    pub struct Link {
        #[primary_key]
        pub account: AccountNumber,
        /// The content id of the account's outbox directory. NOT CHECKED
        /// beyond its length (any 36 bytes that are not all zero are
        /// taken), on purpose, as `at` is not: a root that is no content
        /// id harms only the sender's own mail.
        pub root: [u8; 36],
        /// Where it is pinned: the account of a registered host, or the
        /// zero account for the chain's own Files. NOT CHECKED, ON
        /// PURPOSE: a wrong host harms only the sender's own mail, and
        /// the receiver verifies the host against the registry before it
        /// reaches it.
        pub at: AccountNumber,
        /// THE NUMBER OF THE BLOCK THAT WROTE THE ROW, stamped by the
        /// service. It never repeats and never goes back, across a
        /// delete and a new link too: that is what `clear` rests on.
        pub version: u32,
    }

    /// THE INBOX: the one slot of a pair. "Look at `from`'s outbox link."
    /// 20 bytes of fields.
    #[table(name = "SlotTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Slot {
        pub to: AccountNumber,
        pub from: AccountNumber,
        /// A time, in seconds since 1970: after it the slot is answered
        /// by no query and anybody may sweep it.
        pub expires: u32,
    }

    impl Slot {
        /// `to` first: a receiver reads its own in one range.
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.to, self.from)
        }

        /// The order `sweep` takes them in.
        #[secondary_key(1)]
        pub fn by_expiry(&self) -> (u32, AccountNumber, AccountNumber) {
            (self.expires, self.to, self.from)
        }
    }
}

/// One entry of a `clear`: "I have handled everything under `from`'s link
/// up to the one written in block `version`."
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Handled {
    pub from: psibase::AccountNumber,
    pub version: u32,
}

#[psibase::service(name = "mailbox", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{Handled, MAX_CLEAR, MAX_LIFE, MAX_OWN_EXPIRED, MAX_OWN_READ, MAX_SWEEP};
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    /// The block being made: its number, and its time in seconds.
    fn block() -> (u32, u32) {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let view = psio::PsszView::<BlockHeader>::trusted(&header);
        let micros = i64::from_le_bytes(view.time().bytes()[..8].try_into().unwrap());
        let number = u32::from_le_bytes(view.blockNum().bytes()[..4].try_into().unwrap());
        (number, (micros / 1_000_000) as u32)
    }

    /// THE OUTBOX. The sender's one link: the content id of its outbox
    /// directory and where it is pinned (`at`: a registered host's
    /// account, or the zero account for the chain's own Files; not
    /// checked). The row's version is the number of this block. ONE LINK
    /// A BLOCK for an account: where the row was written in this block,
    /// a second link, and a delete, are refused. A `root` of all zeros
    /// deletes the row. (A delete and THEN a link in one block are both
    /// taken: the row that would refuse the link is gone. So at most one
    /// root is ever written with a block's number for an account, which
    /// is all `clear` needs.)
    #[action]
    fn link(root: [u8; 36], at: AccountNumber) {
        let account = get_sender();
        let (number, _) = block();
        let table = LinkTable::new();
        let old = table.get_index_pk().get(&account);
        check(
            old.as_ref().map_or(true, |row| row.version != number),
            "one link a block: the next block takes this one",
        );
        if root == [0u8; 36] {
            if old.is_some() {
                table.erase(&account);
            }
            return;
        }
        table
            .put(&Link {
                account,
                root,
                at,
                version: number,
            })
            .unwrap();
    }

    /// THE INBOX. The sender's one slot at `to`: "look at my outbox
    /// link", until `expires` (a time in seconds; after this block's and
    /// at most ninety days after it). A slot that is there, expired or
    /// not, is replaced: that is how it is renewed. `to` must be an
    /// account, and not the sender.
    #[action]
    fn notify(to: AccountNumber, expires: u32) {
        let from = get_sender();
        check(to != from, "a slot is at another account");
        check(Accounts::call().exists(to), "no such account");
        let (_, now) = block();
        check(expires > now, "the expiry is a time after this block's");
        check(
            expires - now <= MAX_LIFE,
            "a slot lives ninety days at most",
        );
        SlotTable::new().put(&Slot { to, from, expires }).unwrap();
    }

    /// The sender, a receiver, deletes slots at itself. Each entry names
    /// the sender of a slot and the version of that sender's link the
    /// receiver has handled: the slot is deleted ONLY IF THAT SENDER'S
    /// LINK IS AT OR BELOW IT (or the sender has no link). A slot whose
    /// sender has written its link since stays, silently: there is
    /// something new under it. At most 200 entries.
    ///
    /// AND ITS OWN EXPIRED SLOTS: beside what it names, a clear deletes up
    /// to 8 slots at the sender that are past their expiry, found among
    /// the first 64 of its slots by `from`. An expired slot is answered
    /// by no query, so nothing is lost with it; the receiver's own
    /// transaction takes it away, and the room is the receiver's.
    #[action]
    fn clear(entries: Vec<Handled>) {
        let to = get_sender();
        check(
            entries.len() <= MAX_CLEAR,
            "at most 200 slots are cleared at once",
        );
        let (_, now) = block();
        let slots = SlotTable::new();
        let expired: Vec<AccountNumber> = slots
            .get_index_pk()
            .range((to, AccountNumber::new(0))..)
            .take_while(|slot| slot.to == to)
            .take(MAX_OWN_READ)
            .filter(|slot| slot.expires <= now)
            .take(MAX_OWN_EXPIRED)
            .map(|slot| slot.from)
            .collect();
        for from in expired {
            slots.erase(&(to, from));
        }
        let links = LinkTable::read();
        for entry in entries {
            if slots.get_index_pk().get(&(to, entry.from)).is_none() {
                continue;
            }
            if links
                .get_index_pk()
                .get(&entry.from)
                .map_or(true, |link| link.version <= entry.version)
            {
                slots.erase(&(to, entry.from));
            }
        }
    }

    /// Anybody deletes up to `n` (at most 64) slots past their expiry,
    /// the oldest first.
    #[action]
    fn sweep(n: u32) {
        check(n <= MAX_SWEEP, "at most 64 slots are swept at once");
        let (_, now) = block();
        let table = SlotTable::new();
        let expired: Vec<Slot> = table
            .get_index_by_expiry()
            .iter()
            .take_while(|slot| slot.expires <= now)
            .take(n as usize)
            .collect();
        for slot in expired {
            table.erase(&(slot.to, slot.from));
        }
    }
}

#[cfg(all(test, target_family = "wasm"))]
mod tests;
