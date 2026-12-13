//! KEY NOTES, app `notes-x`: a demonstration of key roots
//! (`packages/user/Vault/README.md`, "Key roots"). Not Chat, and not part
//! of a network's default set.
//!
//! A note is a few bytes SEALED TO THE RECIPIENT'S KEY IN THIS APP, which
//! the sender's plugin derived from the recipient's published roots. The
//! recipient need never have opened this app. The chain keeps the sealed
//! bytes and who sent them; it cannot read them.

/// The most a sealed note is, and the least (a one-time key and a tag).
pub const MAX_SEALED: usize = 2048;
pub const MIN_SEALED: usize = 33 + 16;
/// The most notes kept for one account.
pub const MAX_NOTES: u32 = 1000;

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    #[table(name = "NoteTable", index = 0)]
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
        psio::Serde,
    )]
    pub struct Note {
        pub to: AccountNumber,
        /// The note's place in `to`'s inbox, from 0.
        pub n: u32,
        pub from: AccountNumber,
        pub sealed: Vec<u8>,
    }
    impl Note {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.to, self.n)
        }
    }

    #[table(name = "InboxTable", index = 1)]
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
        psio::Serde,
    )]
    pub struct Inbox {
        #[primary_key]
        pub account: AccountNumber,
        /// How many notes it was sent.
        pub count: u32,
    }
}

#[psibase::service(name = "notes-x", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::*;
    use psibase::services::accounts;
    use psibase::*;

    /// Keeps a sealed note for `to`, from the sender.
    #[action]
    fn post(to: AccountNumber, sealed: Vec<u8>) {
        if sealed.len() < MIN_SEALED || sealed.len() > MAX_SEALED {
            abort_message("a sealed note is 49 to 2048 bytes");
        }
        if !accounts::Wrapper::call().exists(to) {
            abort_message("no such account");
        }
        let inboxes = InboxTable::new();
        let n = inboxes.get_index_pk().get(&to).map_or(0, |row| row.count);
        if n >= MAX_NOTES {
            abort_message("that inbox is full");
        }
        if NoteTable::new()
            .put(&Note {
                to,
                n,
                from: get_sender(),
                sealed,
            })
            .is_err()
            || inboxes
                .put(&Inbox {
                    account: to,
                    count: n + 1,
                })
                .is_err()
        {
            abort_message("a row could not be stored");
        }
    }
}
