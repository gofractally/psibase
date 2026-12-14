//! `roles`: the registry auth services tell who may act as which account
//! (gofractally/psibase#2536). It answers "which accounts may this person
//! act as" across auth services, each of which knows it only for itself.
//!
//! A row is `{user, account, authService, level}`. Only `authService`
//! sets it, and only while it IS `account`'s auth service. The index on
//! `{account, authService}` is what clears an auth service's rows once
//! the account has selected another.
//!
//! It runs on the main thread, as an ordinary service (the owner,
//! 2026-12-13: "Lets maintain it in main thread for now, KISS"). The
//! design's later form is an index service (gofractally/psibase#2405):
//! `apply` is all that would move there; it reads nothing but the message
//! and this table.
//!
//! When an account selects another auth service nothing is removed by
//! that change (it would be unbounded work in `accounts::setAuthServ`):
//! the old rows stop being answered at once, because every read checks
//! the account's auth service as it is now (`roles+1`), and anybody
//! removes them a bounded number at a time (`clear`).
#![allow(non_snake_case)]

/// The most rows one `clear` removes.
pub const MAX_CLEAR: u32 = 64;
/// The most users one `set` names, and the most rows it replaces.
pub const MAX_SET: usize = 64;

/// The levels a row may carry. What they mean is the auth service's:
/// view (see what the account sees), propose (also ask for a send),
/// approve (also count toward a send).
pub const VIEW: u8 = 1;
pub const PROPOSE: u8 = 2;
pub const APPROVE: u8 = 3;

/// The registry's query service: the one account, besides the person
/// asked about, that an auth service answers `roleInfo` to.
pub const QUERY_SERVICE: psibase::AccountNumber = psibase::account!("roles+1");

/// The most auth services one answer of `rolesOf` asks for `roleInfo`.
pub const MAX_ASKED_SERVICES: usize = 8;

/// WHAT ANY AUTH SERVICE MAY ANSWER FOR THE ROLES MENU. An auth service
/// that has something to say of a role beyond "this person may act as it
/// at this level" has the action
///
/// ```text
/// roleInfo(role: AccountNumber, person: AccountNumber) -> RoleInfo
/// ```
///
/// which it answers when the sender is `QUERY_SERVICE` (`roles+1`) or
/// `person` itself, and refuses anybody else; AND IT SAYS SO ONCE, as
/// itself: `roles::informs(true)` (a package's postinstall does it).
///
/// `roles+1` asks the auth service of each row it answers, whichever
/// service that is, by this name, if that service said it answers. A
/// service that did not say so is not asked: its rows read
/// `{public: false, waiting: 0}`. (It has to be known beforehand: a
/// caller cannot go on after a service it called aborted, and calling an
/// action a service does not have is an abort. For the same reason a
/// service that said it answers and then aborts fails the answer of the
/// people who hold a row of it, and of nobody else.) An answer that is
/// not a `RoleInfo` reads as nothing said.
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
pub struct RoleInfo {
    /// Anyone may view the account.
    pub public: bool,
    /// How many things of the account wait for THIS PERSON to decide:
    /// open, still short of what they need, and the person may still
    /// approve (or vote on) them and has not. What the person already
    /// approved, and what has all it needs, is not counted.
    pub waiting: u32,
    /// How many things of the account have all the approvals they need
    /// and only wait to be sent. Sending needs no key and is open to
    /// anyone, so every member, a viewer too, is told this number.
    pub ready: u32,
}

/// One user and its level, as `set` takes them.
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
pub struct Grant {
    pub user: psibase::AccountNumber,
    pub level: u8,
}

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    /// An auth service that said it answers `roleInfo`.
    #[table(name = "InformsTable", index = 1)]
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
    pub struct Informs {
        #[primary_key]
        pub service: AccountNumber,
    }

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
        /// 1 view, 2 propose, 3 approve.
        pub level: u8,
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

    const ONLY: &str = "not authorized: only the account's auth service says who may act as it";
    const LEVEL: &str = "a level is 1 (view), 2 (propose) or 3 (approve)";
    const MIN: AccountNumber = AccountNumber::MIN;
    const MAX: AccountNumber = AccountNumber::MAX;

    /// One message, applied to the index. THE PART THAT IS THE INDEXER'S:
    /// it reads nothing but the message and this table. Level 0 removes.
    fn apply(role: Role) {
        let table = RoleTable::read_write();
        if role.level == 0 {
            table.erase(&(role.user, role.account, role.authService));
        } else {
            table.put(&role).unwrap();
        }
    }

    fn auth_service_of(account: AccountNumber) -> AccountNumber {
        let sender = get_sender();
        if !accounts::Wrapper::call().exists(account)
            || accounts::Wrapper::call().getAuthOf(account) != sender
        {
            abort_message(ONLY);
        }
        sender
    }

    /// The sender, `account`'s auth service, says `user` may act as
    /// `account` at `level` (1 view, 2 propose, 3 approve), or with 0
    /// that it may no longer.
    #[action]
    fn tell(user: AccountNumber, account: AccountNumber, level: u8) {
        let authService = auth_service_of(account);
        if level > APPROVE {
            abort_message(LEVEL);
        }
        apply(Role {
            user,
            account,
            authService,
            level,
        });
    }

    /// The sender, a service, says that it answers `roleInfo(role,
    /// person) -> RoleInfo` to the registry's query service (`answers`),
    /// or that it no longer does.
    #[action]
    fn informs(answers: bool) {
        let table = InformsTable::read_write();
        let service = get_sender();
        if answers {
            table.put(&Informs { service }).unwrap();
        } else {
            table.erase(&service);
        }
    }

    /// The sender, `account`'s auth service, says who may act as
    /// `account`, all of them: every row it told for the account before
    /// that is not named now is removed. At most `MAX_SET` users.
    ///
    /// Returns what it had told before (a service does not read another
    /// service's table): what the auth service needs to say who was
    /// added and who was removed.
    #[action]
    fn set(account: AccountNumber, users: Vec<Grant>) -> Vec<Grant> {
        let authService = auth_service_of(account);
        if users.len() > MAX_SET {
            abort_message("too many users");
        }
        for (i, grant) in users.iter().enumerate() {
            if grant.level == 0 || grant.level > APPROVE {
                abort_message(LEVEL);
            }
            if users[..i].iter().any(|g| g.user == grant.user) {
                abort_message("a user is named twice");
            }
        }
        // (An auth service that keeps to `set` never has more rows than
        // MAX_SET; one that told more, one at a time, is cut here and
        // calls again.)
        let old: Vec<Role> = RoleTable::read()
            .get_index_by_account()
            .range((account, authService, MIN)..=(account, authService, MAX))
            .take(MAX_SET + 1)
            .collect();
        let before = old
            .iter()
            .map(|row| Grant {
                user: row.user,
                level: row.level,
            })
            .collect();
        for row in old {
            if !users.iter().any(|g| g.user == row.user) {
                apply(Role { level: 0, ..row });
            }
        }
        for grant in users {
            apply(Role {
                user: grant.user,
                account,
                authService,
                level: grant.level,
            });
        }
        before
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
        let table = RoleTable::read_write();
        let mut cleared = 0;
        while cleared < most.min(MAX_CLEAR) {
            let Some(row) = table
                .get_index_by_account()
                .range((account, authService, MIN)..=(account, authService, MAX))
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
