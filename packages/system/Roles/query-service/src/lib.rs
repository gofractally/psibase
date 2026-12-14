//! `roles+1`: the accounts a person may act as, read from the table of
//! `roles` (gofractally/psibase#2536). Home's Roles menu asks it once.
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`).
//!
//! A ROW IS ANSWERED ONLY WHILE IT IS TRUE: its auth service is the
//! account's auth service NOW, read from `accounts` for each answer.
//! Rows of a former auth service are never answered, cleared or not.
//!
//! ACCOUNTS OWNED THROUGH `auth-delg` are answered too, at the level
//! approve and marked `owned`. `auth-delg` does not tell the registry
//! yet, so they are read from its own index of owners: a stand-in until
//! it tells.
//!
//! `rolesOf(who)` gives the roles of `who` and, under each, the roles
//! that role has in turn (`via` names the account they are reached
//! through), to `MAX_DEPTH` levels and `MAX_ROLES` rows. The level of a
//! role reached through another is the lowest along the way.
//!
//! Default deny: it answers the signed-in account about itself, and
//! about an account it can reach (the role in use). Anybody else is
//! refused. A request another app's page passes on is answered as
//! nobody.
#![allow(non_snake_case)]

/// The table `auth-delg` keeps: who owns an account. Declared here as
/// that service has it (packages/system/AuthDelegate), to read its index
/// of owners.
#[psibase::service_tables]
mod delegate {
    use psibase::*;

    #[table(name = "AuthDelegateTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AuthDelegateRecord {
        pub account: AccountNumber,
        pub owner: AccountNumber,
    }
    impl AuthDelegateRecord {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, AccountNumber) {
            (self.owner, self.account)
        }
    }
}

// (`tables`: the declaration above is tied to this service only to be
// compiled; it is always opened on `auth-delg`.)
#[psibase::service(name = "roles+1", tables = "delegate")]
mod service {
    use crate::delegate::AuthDelegateTable;
    use auth_multi::read;
    use psibase::services::{accounts, auth_delegate, http_server, transact};
    use psibase::*;
    use roles::tables::RoleTable;

    const SIGN_IN: &str = "not authorized: sign in to be answered about yourself";
    const NOT_YOURS: &str = "not authorized: only an account you may act as";
    const MIN: AccountNumber = AccountNumber::MIN;
    const MAX: AccountNumber = AccountNumber::MAX;
    /// How far roles of roles are followed, and the most rows answered.
    const MAX_DEPTH: usize = 5;
    const MAX_ROLES: usize = 64;

    /// An account `who` may act as.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Role {
        account: AccountNumber,
        /// The auth service that says so: the account's own.
        authService: AccountNumber,
        /// `view`, `propose` or `approve`: the lowest along the way.
        level: String,
        /// Anyone may view the account.
        public: bool,
        /// Owned outright (`auth-delg`): full control.
        owned: bool,
        /// The role it is reached through, when not `who`'s own.
        via: Option<AccountNumber>,
        /// It has roles of its own.
        deeper: bool,
        /// Proposals of the account that wait for the one it is reached
        /// by (`who`, or `via`) to approve.
        waiting: u32,
    }

    fn auth_of(account: AccountNumber) -> Option<AccountNumber> {
        accounts::Wrapper::call()
            .exists(account)
            .then(|| accounts::Wrapper::call().getAuthOf(account))
    }

    /// The accounts `user` itself may act as: (account, auth service,
    /// level, owned).
    fn direct(user: AccountNumber) -> Vec<(AccountNumber, AccountNumber, u8, bool)> {
        let mut found: Vec<(AccountNumber, AccountNumber, u8, bool)> =
            RoleTable::with_service(roles::SERVICE)
                .get_index_pk()
                .range((user, MIN, MIN)..=(user, MAX, MAX))
                .take(MAX_ROLES)
                .filter(|row| auth_of(row.account) == Some(row.authService))
                .map(|row| (row.account, row.authService, row.level, false))
                .collect();
        let delegate = auth_delegate::SERVICE;
        for row in AuthDelegateTable::with_service(delegate)
            .get_index_by_owner()
            .range((user, MIN)..=(user, MAX))
            .take(MAX_ROLES)
        {
            if auth_of(row.account) == Some(delegate)
                && !found.iter().any(|(account, ..)| *account == row.account)
            {
                found.push((row.account, delegate, roles::APPROVE, true));
            }
        }
        found
    }

    /// The roles of `who`, then theirs, breadth first.
    fn roles_of(who: AccountNumber) -> Vec<Role> {
        let now = transact::Wrapper::call()
            .currentBlock()
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks() as u32;
        let mut result: Vec<Role> = Vec::new();
        // (account, the lowest level so far, depth)
        let mut frontier: Vec<(AccountNumber, u8, usize)> = vec![(who, roles::APPROVE, 0)];
        let mut at = 0;
        while at < frontier.len() && result.len() < MAX_ROLES {
            let (from, from_level, depth) = frontier[at];
            at += 1;
            for (account, authService, level, owned) in direct(from) {
                if account == who || result.iter().any(|role| role.account == account) {
                    continue;
                }
                if result.len() >= MAX_ROLES {
                    break;
                }
                let level = level.min(from_level);
                let by_basic = authService == auth_multi::SERVICE;
                result.push(Role {
                    account,
                    authService,
                    level: auth_multi::level_word(level).to_string(),
                    public: by_basic && read::record(account).is_some_and(|r| r.public),
                    owned,
                    via: (from != who).then_some(from),
                    deeper: false,
                    waiting: if by_basic {
                        read::waiting_count(from, account, now)
                    } else {
                        0
                    },
                });
                if depth + 1 < MAX_DEPTH {
                    frontier.push((account, level, depth + 1));
                }
            }
        }
        for role in &mut result {
            role.deeper = !direct(role.account).is_empty();
        }
        result
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    #[psio::graphql_object]
    impl Query {
        /// The accounts `who` may act as. `who` is the signed-in account,
        /// or an account it may act as (the role in use).
        fn rolesOf(&self, who: AccountNumber) -> Result<Vec<Role>, String> {
            let Some(user) = self.user else {
                return Err(SIGN_IN.into());
            };
            if who != user && !roles_of(user).iter().any(|role| role.account == who) {
                return Err(NOT_YOURS.into());
            }
            Ok(roles_of(who))
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };
        serve_pql(&request, &Query { user })
    }
}
