//! `roles`: the registry auth services tell who may act as which account
//! (PROTOTYPE, gofractally/psibase#2536). It answers "which accounts may
//! this user act as" across auth services, each of which knows it only
//! for itself.
//!
//! IT IS A STAND-IN FOR AN INDEXER (gofractally/psibase#2405), which head
//! does not have. In that design an auth service SENDS A MESSAGE ("this
//! user may / may no longer act as this account, by me") and does no
//! database work for the registry while a block is applied; the indexer
//! consumes the messages in order into a store of its own, which every
//! producer verifies: consensus state that follows the head, not history
//! a node may prune. Here the message is the action `tell`, and it is
//! applied at once, inline, to this service's own table, which stands in
//! for the indexer's store. What differs from an indexer:
//!
//! - it runs on the block path, inside the transaction that sent it, and
//!   is billed to that transaction; there is no gas limit per message;
//! - no separate thread and no root of its own;
//! - a failure of this service's code fails the sender's transaction,
//!   where an indexer's failure would be recorded and the sender go on;
//! - the one check (`tell`: the sender is the account's auth service now)
//!   reads `accounts` at the moment of the call; an indexer would need it
//!   made when the message is sent.
//!
//! `apply` is all that would move into the indexer: it reads nothing but
//! the message and this table.
//!
//! When an account selects another auth service nothing is removed by
//! that change (it would be unbounded work in `accounts::setAuthServ`):
//! the old rows stop being answered at once, because every read checks
//! the account's auth service as it is now (`roles+1`), and anybody
//! removes them a bounded number at a time (`clear`).
#![allow(non_snake_case)]

/// The most rows one `clear` removes.
pub const MAX_CLEAR: u32 = 64;

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "RoleTable", index = 0)]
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
    pub struct Role {
        pub user: AccountNumber,
        pub account: AccountNumber,
        pub authService: AccountNumber,
    }
    impl Role {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, AccountNumber) {
            (self.user, self.account, self.authService)
        }
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, AccountNumber, AccountNumber) {
            (self.account, self.authService, self.user)
        }
    }
}

#[psibase::service(name = "roles", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::*;
    use psibase::services::accounts;
    use psibase::*;

    /// One message, applied to the index. THE PART THAT IS THE INDEXER'S:
    /// it reads nothing but the message and this table.
    fn apply(role: Role, granted: bool) {
        let table = RoleTable::read_write();
        if granted {
            table.put(&role).unwrap();
        } else {
            table.erase(&(role.user, role.account, role.authService));
        }
    }

    /// The sender, `account`'s auth service, says `user` may (`granted`)
    /// or may no longer act as `account`.
    #[action]
    fn tell(user: AccountNumber, account: AccountNumber, granted: bool) {
        let sender = get_sender();
        if accounts::Wrapper::call().getAuthOf(account) != sender {
            abort_message("not authorized: only the account's auth service says who may act as it");
        }
        apply(
            Role {
                user,
                account,
                authService: sender,
            },
            granted,
        );
    }

    /// Removes rows that `authService` told for `account`, now that it is
    /// no longer the account's auth service: at most `most` (and at most
    /// `MAX_CLEAR`). Anybody may. Returns how many.
    #[action]
    fn clear(account: AccountNumber, authService: AccountNumber, most: u32) -> u32 {
        if accounts::Wrapper::call().exists(account)
            && accounts::Wrapper::call().getAuthOf(account) == authService
        {
            abort_message("it is still the account's auth service");
        }
        let (min, max) = (AccountNumber::MIN, AccountNumber::MAX);
        let table = RoleTable::read_write();
        let mut cleared = 0;
        while cleared < most.min(MAX_CLEAR) {
            let Some(row) = table
                .get_index_by_account()
                .range((account, authService, min)..=(account, authService, max))
                .next()
            else {
                break;
            };
            table.remove(&row);
            cleared += 1;
        }
        cleared
    }
}

#[cfg(test)]
mod tests;
