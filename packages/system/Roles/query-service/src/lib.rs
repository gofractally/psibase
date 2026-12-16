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
//! ACCOUNTS OWNED THROUGH `auth-delg` are answered without a row here:
//! OWNERSHIP IS READ, NOT COPIED. A query service reads no other
//! service's table, so `auth-delg` is asked (`ownedBy`, a read) for each
//! account on the way, and each account it names is answered only while
//! `auth-delg` is its auth service now, like any row. Marked `owned`,
//! level approve. Nobody asks the owner before an account names it
//! (`auth-delg::newAccount`, `setOwner`), so for each account the rows of
//! the registry come first and what it owns after, in auth-delg's order: an
//! account that only names a person its owner never takes the place of a
//! role an auth service told.
//!
//! `rolesOf(who)` gives the roles of `who` and, under each, the roles
//! that role has in turn (`via` names the account they are reached
//! through), to `MAX_DEPTH` levels and `MAX_ROLES` rows. The level of a
//! role reached through another is the lowest along the way.
//! When rows were left out (the bound on rows, or on what is read of one
//! account) the last row answered carries `more: true`.
//!
//! Default deny: it answers the signed-in account about itself, and
//! about an account it can reach (the role in use). Anybody else is
//! refused. A request another app's page passes on is answered as
//! nobody.
#![allow(non_snake_case)]

#[psibase::service(name = "roles+1")]
mod service {
    use psibase::services::{accounts, auth_delegate, http_server};
    use psibase::*;
    use roles::tables::{InformsTable, RoleTable};
    use roles::RoleInfo;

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
        /// Proposals of the account that have their approvals and only
        /// wait to be sent (anyone may send them).
        ready: u32,
        /// On the last row only, and only when rows were left out (the
        /// bound on rows, or on what is read of one account): true.
        more: Option<bool>,
    }

    fn auth_of(account: AccountNumber) -> Option<AccountNumber> {
        accounts::Wrapper::call()
            .exists(account)
            .then(|| accounts::Wrapper::call().getAuthOf(account))
    }

    /// One account `user` itself may act as: (account, auth service,
    /// level, owned).
    type Direct = (AccountNumber, AccountNumber, u8, bool);

    /// What was read of one account, kept for the length of one answer.
    struct Read {
        of: AccountNumber,
        /// What the registry was told (`None`: not read yet), and whether
        /// rows were left out.
        told: Option<(Vec<Direct>, bool)>,
        /// What it owns through `auth-delg`, in that service's order.
        owned: Option<(Vec<Direct>, bool)>,
    }

    #[derive(Default)]
    struct Reads(Vec<Read>);

    impl Reads {
        fn of(&mut self, user: AccountNumber) -> &mut Read {
            let at = match self.0.iter().position(|read| read.of == user) {
                Some(at) => at,
                None => {
                    self.0.push(Read {
                        of: user,
                        told: None,
                        owned: None,
                    });
                    self.0.len() - 1
                }
            };
            &mut self.0[at]
        }

        /// The rows of the registry that name `user`, while each is true.
        fn told(&mut self, user: AccountNumber) -> (Vec<Direct>, bool) {
            self.of(user)
                .told
                .get_or_insert_with(|| {
                    let index = RoleTable::with_service(roles::SERVICE).get_index_pk();
                    let mut rows = index.range((user, MIN, MIN)..=(user, MAX, MAX));
                    let found = rows
                        .by_ref()
                        .take(MAX_ROLES)
                        .filter(|row| auth_of(row.account) == Some(row.authService))
                        .map(|row| {
                            (
                                row.account,
                                row.authService,
                                row.level,
                                row.authService == auth_delegate::SERVICE,
                            )
                        })
                        .collect();
                    (found, rows.next().is_some())
                })
                .clone()
        }

        /// The accounts `user` owns: `auth-delg` is asked, and each is
        /// answered only while `auth-delg` is its auth service now.
        fn owned(&mut self, user: AccountNumber) -> (Vec<Direct>, bool) {
            self.of(user)
                .owned
                .get_or_insert_with(|| {
                    // One more than is answered: whether there are more.
                    let named =
                        auth_delegate::Wrapper::call().ownedBy(user, MIN, MAX_ROLES as u16 + 1);
                    let cut = named.len() > MAX_ROLES;
                    let found = named
                        .into_iter()
                        .take(MAX_ROLES)
                        .filter(|account| auth_of(*account) == Some(auth_delegate::SERVICE))
                        .map(|account| (account, auth_delegate::SERVICE, roles::APPROVE, true))
                        .collect();
                    (found, cut)
                })
                .clone()
        }
    }

    fn level_word(level: u8) -> &'static str {
        match level {
            roles::VIEW => "view",
            roles::PROPOSE => "propose",
            roles::APPROVE => "approve",
            _ => "none",
        }
    }

    /// Asks `auth_service` its `roleInfo(role, person)`, if it said that
    /// it answers (`roles::informs`): a service that did not is not
    /// asked and has said nothing, `{false, 0}`, for this row. At most
    /// `roles::MAX_ASKED_SERVICES` different services are asked for one
    /// answer (`asked`); rows of further services get nothing said.
    fn role_info(
        asked: &mut Vec<AccountNumber>,
        auth_service: AccountNumber,
        role: AccountNumber,
        person: AccountNumber,
    ) -> RoleInfo {
        #[derive(psio::PsszPack)]
        struct Args {
            role: AccountNumber,
            person: AccountNumber,
        }
        if InformsTable::with_service(roles::SERVICE)
            .get_index_pk()
            .get(&auth_service)
            .is_none()
        {
            return RoleInfo::default();
        }
        if !asked.contains(&auth_service) {
            if asked.len() >= roles::MAX_ASKED_SERVICES {
                return RoleInfo::default();
            }
            asked.push(auth_service);
        }
        let answer = psibase::call_or_abort(
            get_service(),
            auth_service,
            MethodNumber::from("roleInfo"),
            &psio::to_pssz(&Args { role, person }),
            0,
        );
        psio::from_pssz::<RoleInfo>(&answer).unwrap_or_default()
    }

    /// One walk from `who`, breadth first, adding to `result` what is not
    /// in it. `with_owned`: owned accounts are followed too, after the
    /// registry's rows of each account. Returns whether rows were left out.
    fn walk(
        who: AccountNumber,
        with_owned: bool,
        reads: &mut Reads,
        asked: &mut Vec<AccountNumber>,
        result: &mut Vec<Role>,
    ) -> bool {
        let mut cut = false;
        // (account, the lowest level so far, depth)
        let mut frontier: Vec<(AccountNumber, u8, usize)> = vec![(who, roles::APPROVE, 0)];
        let mut at = 0;
        while at < frontier.len() {
            let (from, from_level, depth) = frontier[at];
            at += 1;
            let (mut rows, mut more) = reads.told(from);
            if with_owned {
                let (owned, more_owned) = reads.owned(from);
                rows.extend(owned);
                more |= more_owned;
            }
            cut |= more;
            for (account, authService, level, owned) in rows {
                if account == who || frontier.iter().any(|(seen, ..)| *seen == account) {
                    continue;
                }
                let level = level.min(from_level);
                if !result.iter().any(|role| role.account == account) {
                    if result.len() >= MAX_ROLES {
                        return true;
                    }
                    // What only the account's auth service knows is asked
                    // of it, whichever service it is (`roles::RoleInfo`).
                    let info = role_info(asked, authService, account, from);
                    result.push(Role {
                        account,
                        authService,
                        level: level_word(level).to_string(),
                        public: info.public,
                        owned,
                        via: (from != who).then_some(from),
                        deeper: false,
                        waiting: info.waiting,
                        ready: info.ready,
                        more: None,
                    });
                }
                if depth + 1 < MAX_DEPTH {
                    frontier.push((account, level, depth + 1));
                }
            }
        }
        cut
    }

    /// The roles of `who`, then theirs; and whether rows were left out.
    ///
    /// WHAT AUTH SERVICES TOLD THE REGISTRY COMES FIRST, whole (the first
    /// walk); what is reached by owning an account comes after it (the
    /// second). Anybody can name a person the owner of an account, so the
    /// bound on rows cuts those and never a role an auth service told.
    fn roles_of(who: AccountNumber) -> (Vec<Role>, bool) {
        let mut result: Vec<Role> = Vec::new();
        let mut reads = Reads::default();
        let mut asked: Vec<AccountNumber> = Vec::new();
        let mut cut = walk(who, false, &mut reads, &mut asked, &mut result);
        cut |= walk(who, true, &mut reads, &mut asked, &mut result);
        for role in &mut result {
            role.deeper =
                !reads.told(role.account).0.is_empty() || !reads.owned(role.account).0.is_empty();
        }
        (result, cut)
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn may_ask(&self, who: AccountNumber) -> Result<(), String> {
            let Some(user) = self.user else {
                return Err(SIGN_IN.into());
            };
            if who != user && !roles_of(user).0.iter().any(|role| role.account == who) {
                return Err(NOT_YOURS.into());
            }
            Ok(())
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// The accounts `who` may act as. `who` is the signed-in account,
        /// or an account it may act as (the role in use).
        fn rolesOf(&self, who: AccountNumber) -> Result<Vec<Role>, String> {
            self.may_ask(who)?;
            let (mut roles, cut) = roles_of(who);
            // Rows were left out: said on the last row answered.
            if let (true, Some(last)) = (cut, roles.last_mut()) {
                last.more = Some(true);
            }
            Ok(roles)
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
