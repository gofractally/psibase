//! `roles`: the registry auth services tell who may act as which account
//! (gofractally/psibase#2536). It answers "which accounts may this person
//! act as" across auth services, each of which knows it only for itself:
//! every auth service publishes its one layer here (who may act as the
//! account), and updates it whenever that changes.
//!
//! A row is `{user, account, authService, level}` (and `kind`, which is
//! a function of `authService`: see `kind_of`).
//!
//! THE RULE (gofractally/psibase#2593): A SERVICE WRITES ROWS ONLY UNDER
//! ITS OWN NAME, AND A ROW IS ANSWERED ONLY WHILE THAT SERVICE HOLDS A
//! SLOT OF THE ACCOUNT (its manager, its owner, or both); the `slot` an
//! answer or an event says is whichever it holds when it is read. Nothing
//! of the slot is stored.
//!
//! So a writer need not hold a slot when it writes (an account names its
//! owner in `auth-delg` before it makes `auth-delg` its auth service). What
//! that opens: any service may write a row that names any user for any
//! account. It has to BE a service (an account with code), and its rows
//! stand under its name: they can only ever be answered if THE ACCOUNT
//! ITSELF later puts that service in one of its slots. Until then they are
//! never answered, and anybody may remove them (`clear`).
//!
//! It runs on the main thread, as an ordinary service (the owner,
//! 2026-12-13: "Lets maintain it in main thread for now, KISS"). The
//! design's later form is an index service (gofractally/psibase#2405).
//!
//! When an account changes a slot nothing is removed or told by that
//! change: `accounts` does not call here (a fault of this service would
//! then stop an account from changing its auth service, and a callee's
//! abort cannot be contained). The rows of the service that left stop
//! being answered at once, because every read checks the account's slots
//! as they are now (`roles+1`), and anybody removes them a bounded number
//! at a time (`clear`).
//!
//! ROWS OF `auth-delg` ARE OWNERSHIP (`OWNED_BY`): an account names a
//! person its owner without any act of that person. They are kept apart in
//! the table's order (the key's second part), so that however many there
//! are they never take the place of a role a person holds by membership in
//! a bounded read, and an answer lists them after those and marks them
//! `owned`.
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

/// The service whose rows are ownership (see the top of this file).
pub const OWNED_BY: psibase::AccountNumber = psibase::account!("auth-delg");

/// Which slots of an account a service holds: the two bits of a `slot`.
/// 0: neither (its rows are not answered).
pub const SLOT_MANAGER: u8 = 1;
pub const SLOT_OWNER: u8 = 2;

/// The slots `service` holds, of an account whose manager is `manager`
/// and whose owner row names `owner` (none: its manager is its owner).
pub fn slots_held(
    manager: psibase::AccountNumber,
    owner: Option<psibase::AccountNumber>,
    service: psibase::AccountNumber,
) -> u8 {
    let is_manager = manager == service;
    let is_owner = match owner {
        Some(owner) => owner == service,
        None => is_manager,
    };
    (if is_manager { SLOT_MANAGER } else { 0 }) | (if is_owner { SLOT_OWNER } else { 0 })
}

/// The slots of `account` that `service` holds now, asked of `accounts`
/// (two reads there). 0 for an account that does not exist.
pub fn slots_of(account: psibase::AccountNumber, service: psibase::AccountNumber) -> u8 {
    use psibase::services::accounts;
    #[allow(unused_imports)]
    use psibase::*;
    match accounts::Wrapper::call().getAccount(account) {
        Some(row) => slots_held(
            row.authService,
            accounts::Wrapper::call().getOwnerRow(account),
            service,
        ),
        None => 0,
    }
}

/// `both`, `owner`, `manager`; `none` for 0.
pub fn slot_word(slot: u8) -> &'static str {
    match slot {
        3 => "both",
        SLOT_OWNER => "owner",
        SLOT_MANAGER => "manager",
        _ => "none",
    }
}

/// THE REGISTRY'S UI EVENTS (gofractally/psibase#2593): declarations only.
/// Each is sent to the USER its row names, and to nobody else, after the
/// row was written, and only when the row changed.
///
/// An event carries what this service has. What an answer of `rolesOf`
/// says beyond it (`via`, `deeper`: the walk through roles of roles;
/// `public`, `waiting`, `ready`: the auth service's own) is the query's:
/// whoever shows a person their roles asks `rolesOf` again for the
/// account an event names (a read caused by an event, not by a clock).
///
/// NOT TOLD: that an account changed a slot (see the top of this file).
/// A row whose service left the account is no longer answered, and no
/// event says so.
#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RolesUi {
    /// The row is there now, at `level` (1 view, 2 propose, 3 approve):
    /// new, or its level changed. `slot` is which of the account's slots
    /// `authService` holds as this is emitted (`SLOT_MANAGER`,
    /// `SLOT_OWNER`, both; 0: none yet, the row is not answered until
    /// the account puts the service in a slot, which no event tells).
    /// `owned`: a row of ownership.
    #[bit(0)]
    Set {
        user: psibase::AccountNumber,
        account: psibase::AccountNumber,
        authService: psibase::AccountNumber,
        slot: u8,
        level: u8,
        owned: bool,
    },
    /// The row is gone: its key.
    #[bit(1)]
    Removed {
        user: psibase::AccountNumber,
        account: psibase::AccountNumber,
        authService: psibase::AccountNumber,
    },
}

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

/// The second part of a row's key: 0 a role told by an auth service of
/// members, 1 a row of ownership (`OWNED_BY`).
pub fn kind_of(auth_service: psibase::AccountNumber) -> u8 {
    (auth_service == OWNED_BY) as u8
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
        /// `crate::kind_of(authService)`: 0 a role by membership, 1 a row
        /// of ownership. It is here because a key is made of members: it
        /// is the second part of the row's key, which keeps the two kinds
        /// apart in the table's order.
        pub kind: u8,
    }
    impl Role {
        /// (The second part keeps rows of ownership after the others
        /// and apart from them: `crate::kind_of`.)
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u8, AccountNumber, AccountNumber) {
            (self.user, self.kind, self.account, self.authService)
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
    use psibase::*;

    const ONLY: &str = "not authorized: only a service says who may act as an account";
    const LEVEL: &str = "a level is 1 (view), 2 (propose) or 3 (approve)";
    const MIN: AccountNumber = AccountNumber::MIN;
    const MAX: AccountNumber = AccountNumber::MAX;

    /// One message, applied to the index, and told to the user it names
    /// if it changed the row. Level 0 removes. `slot`: what the writer
    /// holds of the account now.
    fn apply(role: Role, slot: u8) {
        let table = RoleTable::read_write();
        let key = (role.user, role.kind, role.account, role.authService);
        let before = table.get_index_pk().get(&key);
        if role.level == 0 {
            if before.is_some() {
                table.erase(&key);
                RolesUi::Removed {
                    user: role.user,
                    account: role.account,
                    authService: role.authService,
                }
                .emit(&each_once(&[role.user]));
            }
        } else if before.as_ref() != Some(&role) {
            table.put(&role).unwrap();
            RolesUi::Set {
                user: role.user,
                account: role.account,
                authService: role.authService,
                slot,
                level: role.level,
                owned: role.authService == OWNED_BY,
            }
            .emit(&each_once(&[role.user]));
        }
    }

    /// The sender, which must be a service: the name its rows stand under.
    fn writer() -> AccountNumber {
        let sender = get_sender();
        let code = kv_get::<CodeRow, _>(
            &KvHandle::new(DbId::Native, &[], KvMode::Read),
            &code_key(sender),
        )
        .unwrap();
        if !code.is_some_and(|code| code.codeHash != Checksum256::default()) {
            abort_message(ONLY);
        }
        sender
    }

    /// The sender, a service, says `user` may act as `account` at `level`
    /// (1 view, 2 propose, 3 approve), or with 0 that it may no longer.
    /// The row stands under the sender's name and is answered while the
    /// sender holds a slot of `account`.
    #[action]
    fn tell(user: AccountNumber, account: AccountNumber, level: u8) {
        let authService = writer();
        if level > APPROVE {
            abort_message(LEVEL);
        }
        apply(
            Role {
                user,
                account,
                authService,
                level,
                kind: kind_of(authService),
            },
            slots_of(account, authService),
        );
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

    /// The sender, a service, says who may act as `account`, all of them:
    /// every row it told for the account before that is not named now is
    /// removed. At most `MAX_SET` users.
    ///
    /// Returns what it had told before (a service does not read another
    /// service's table): what the auth service needs to say who was
    /// added and who was removed.
    #[action]
    fn set(account: AccountNumber, users: Vec<Grant>) -> Vec<Grant> {
        let authService = writer();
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
        let slot = slots_of(account, authService);
        for row in old {
            if !users.iter().any(|g| g.user == row.user) {
                apply(Role { level: 0, ..row }, slot);
            }
        }
        for grant in users {
            apply(
                Role {
                    user: grant.user,
                    account,
                    authService,
                    level: grant.level,
                    kind: kind_of(authService),
                },
                slot,
            );
        }
        before
    }

    /// Removes rows that `authService` told for `account`, while it holds
    /// NEITHER slot of the account (it left, or the account never chose
    /// it): at most `most` (and at most `MAX_CLEAR`). Anybody may. Each
    /// user is told its row is gone. Returns how many.
    #[action]
    fn clear(account: AccountNumber, authService: AccountNumber, most: u32) -> u32 {
        if slots_of(account, authService) != 0 {
            abort_message("it still holds a slot of the account");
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
            RolesUi::Removed {
                user: row.user,
                account: row.account,
                authService: row.authService,
            }
            .emit(&each_once(&[row.user]));
            cleared += 1;
        }
        cleared
    }
}

#[cfg(test)]
mod tests;
