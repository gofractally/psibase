//! `roles+1`: the accounts a person may act as, read from the table of
//! `roles` (gofractally/psibase#2536). Home's Roles menu asks it once.
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`).
//!
//! A ROW IS ANSWERED ONLY WHILE IT IS TRUE: its auth service holds a slot
//! of the account NOW (its manager, its owner, or both), read from
//! `accounts` for each answer, and `slot` says which. Rows of a service
//! that left the account, or that the account never chose, are never
//! answered, cleared or not. If two services hold the two slots of an
//! account and both name the same person, that person is answered ONE
//! row of the account in `rolesOf` (the first in the table's order; the
//! account is one role), and `actorsOf` answers both.
//!
//! ACCOUNTS OWNED THROUGH `auth-delg` are rows like any other: that
//! service publishes them (`setOwner`, `newAccount`). Nobody asks the
//! owner before an account names it, so for each account the roles a
//! person holds by membership come first and what it owns after: an
//! account that only names a person its owner never takes the place of a
//! role an auth service told, however many such accounts there are (the
//! two kinds are apart in the table's key). Marked `owned`.
//!
//! `rolesOf(who)` gives the roles of `who` and, under each, the roles
//! that role has in turn (`via` names the account they are reached
//! through), to `MAX_DEPTH` levels and `MAX_ROLES` rows. The level of a
//! role reached through another is the lowest along the way.
//! When rows were left out (the bound on rows, or on what is read of one
//! account) the last row answered carries `more: true`.
//!
//! `rolesOf` is default deny: it answers the signed-in account about
//! itself, and about an account it can reach (the role in use). Anybody
//! else is refused. A request another app's page passes on is answered as
//! nobody.
//!
//! `actorsOf(account)` and `actorsOfEach(accounts)` answer ANYBODY who may
//! act as an account, one layer: the rows of the services in its two
//! slots, read through the table's index by account. (Who controls an
//! account is public, as its slots are.)
//!
//! `waiting` and `ready` are the auth service's own counts (`roleInfo`).
//! TO BE TAKEN FROM THE AUTH SERVICE'S OWN PLUGIN AS LIVE FIELDS: the
//! registry tells nobody when they change, and nothing new is to be
//! built on `roleInfo`.
#![allow(non_snake_case)]

#[psibase::service(name = "roles+1")]
mod service {
    use psibase::services::{accounts, http_server};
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
        /// Which of the account's slots `authService` holds: `both`,
        /// `owner` or `manager`.
        slot: String,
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

    /// One account `user` itself may act as: (account, auth service,
    /// level, owned, slot).
    type Direct = (AccountNumber, AccountNumber, u8, bool, u8);

    /// What was read of one account, kept for the length of one answer.
    struct Read {
        of: AccountNumber,
        /// The roles it holds by membership (`None`: not read yet), and
        /// whether rows were left out.
        told: Option<(Vec<Direct>, bool)>,
        /// The accounts that name it their owner.
        owned: Option<(Vec<Direct>, bool)>,
    }

    #[derive(Default)]
    struct Reads(Vec<Read>);

    /// The rows of one kind that name `user`, while each is true: at most
    /// `MAX_ROLES` are read.
    fn rows_of(user: AccountNumber, kind: u8) -> (Vec<Direct>, bool) {
        let index = RoleTable::with_service(roles::SERVICE).get_index_pk();
        let mut rows = index.range((user, kind, MIN, MIN)..=(user, kind, MAX, MAX));
        let found = rows
            .by_ref()
            .take(MAX_ROLES)
            .filter_map(|row| {
                let slot = roles::slots_of(row.account, row.authService);
                (slot != 0).then_some((row.account, row.authService, row.level, kind == 1, slot))
            })
            .collect();
        (found, rows.next().is_some())
    }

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

        /// The roles `user` holds by membership.
        fn told(&mut self, user: AccountNumber) -> (Vec<Direct>, bool) {
            self.of(user)
                .told
                .get_or_insert_with(|| rows_of(user, 0))
                .clone()
        }

        /// The accounts that name `user` their owner.
        fn owned(&mut self, user: AccountNumber) -> (Vec<Direct>, bool) {
            self.of(user)
                .owned
                .get_or_insert_with(|| rows_of(user, 1))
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
            for (account, authService, level, owned, slot) in rows {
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
                        slot: roles::slot_word(slot).to_string(),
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
    /// THE ROLES HELD BY MEMBERSHIP COME FIRST, whole (the first walk);
    /// what is reached by owning an account comes after it (the second).
    /// Anybody can name a person the owner of an account, so the bound on
    /// rows cuts those and never a role held by membership.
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

    /// One that may act as an account: a row of a service in one of the
    /// account's slots.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Actor {
        user: AccountNumber,
        /// The service that says so, and which of the account's slots it
        /// holds: `both`, `owner` or `manager`.
        authService: AccountNumber,
        slot: String,
        /// `view`, `propose` or `approve`.
        level: String,
        /// A row of ownership.
        owned: bool,
    }

    /// Who may act as `account`, one layer: the rows of its manager
    /// service, then those of its owner service where that is another;
    /// at most `roles::MAX_SET` of each. `None`: no such account.
    fn actors_of(account: AccountNumber) -> Option<Vec<Actor>> {
        let row = accounts::Wrapper::call().getAccount(account)?;
        let owner = accounts::Wrapper::call().getOwnerRow(account);
        let mut services = vec![row.authService];
        if let Some(owner) = owner {
            if owner != row.authService {
                services.push(owner);
            }
        }
        let index = RoleTable::with_service(roles::SERVICE).get_index_by_account();
        let mut result = Vec::new();
        for service in services {
            let slot = roles::slots_held(row.authService, owner, service);
            for told in index
                .range((account, service, MIN)..=(account, service, MAX))
                .take(roles::MAX_SET)
            {
                result.push(Actor {
                    user: told.user,
                    authService: service,
                    slot: roles::slot_word(slot).to_string(),
                    level: level_word(told.level).to_string(),
                    owned: service == roles::OWNED_BY,
                });
            }
        }
        Some(result)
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

        /// Who may act as `account`, one layer (not those who may act as
        /// them in turn). Answered to anybody. None: no such account.
        fn actorsOf(&self, account: AccountNumber) -> Option<Vec<Actor>> {
            actors_of(account)
        }

        /// `actorsOf` of each of `accounts` (at most 64), in the order
        /// asked, none at the place of an account that does not exist.
        fn actorsOfEach(
            &self,
            accounts: Vec<AccountNumber>,
        ) -> Result<Vec<Option<Vec<Actor>>>, String> {
            if accounts.len() > 64 {
                return Err("at most 64 accounts in one query".into());
            }
            Ok(accounts.into_iter().map(actors_of).collect())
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
