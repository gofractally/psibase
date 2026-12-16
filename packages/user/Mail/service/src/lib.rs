//! MAIL ON CHAIN: ONE NOTICE FOR A PAIR OF ACCOUNTS, AND NOTHING ELSE.
//!
//! A notice says "`from` has letters for `to`": the receiver's page then
//! fetches them from the sender's own files (`apps/mail/to/<receiver>` in
//! Files), where they are sealed to the receiver. NO LETTER, NO SUBJECT, NO
//! COUNT AND NO TIME IS HERE: however many letters two accounts write, the
//! chain's rows say only that one wrote to the other at least once.
//!
//! WHY THIS IS NOT THE `mailbox` SERVICE (packages/user/Mailbox), which is
//! the network's inbox for every app: its client plugin answers only the
//! coordinator (Home's own page), no coordinator is built yet, and a
//! plugin's action of another service is signed only with that service's
//! own word that the person allowed it. This row is the same shape as a
//! slot there (to, from), so that Mail moves to it when Home coordinates.
//! See ../README.md, "Not built".
//!
//! EVERY ACTION IS TAKEN ONLY FROM THE ACCOUNT IT IS ABOUT: a notice is
//! `from`'s because `from` sent the transaction; only `to` deletes it.
//! NO EVENTS: one would hand the pair to whoever reads events.
//!
//! READS are the query service's (`r-mail`), default deny.

#![allow(non_snake_case)]

/// The most notices one `clear` names.
pub const MAX_CLEAR: usize = 200;

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// "`from` has letters for `to`, in its own files."
    #[table(name = "NoticeTable", index = 0)]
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
    pub struct Notice {
        pub to: AccountNumber,
        pub from: AccountNumber,
    }

    impl Notice {
        /// `to` first: a receiver reads its own in one range.
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.to, self.from)
        }
    }
}

#[psibase::service(name = "mail", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::MAX_CLEAR;
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::*;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    /// The sender's one notice at `to`. Sent again it is the same row:
    /// nothing is added. `to` must be an account, and not the sender.
    #[action]
    fn notify(to: AccountNumber) {
        let from = get_sender();
        check(to != from, "a notice is at another account");
        check(Accounts::call().exists(to), "no such account");
        NoticeTable::new().put(&Notice { to, from }).unwrap();
    }

    /// The sender, a receiver, deletes notices at itself: each names who
    /// left it. One that is not there is passed over. At most 200.
    #[action]
    fn clear(from: Vec<AccountNumber>) {
        let to = get_sender();
        check(
            from.len() <= MAX_CLEAR,
            "at most 200 notices are cleared at once",
        );
        let table = NoticeTable::new();
        for from in from {
            if table.get_index_pk().get(&(to, from)).is_some() {
                table.erase(&(to, from));
            }
        }
    }
}

#[cfg(all(test, target_family = "wasm"))]
mod tests;
