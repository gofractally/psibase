//! The `auth-delg` service: an account's authority is its owner's. The
//! Rust form of `../../src/AuthDelegate.cpp`: the same table, rows, order
//! of checks and texts.

#[psibase::service_tables]
pub mod tables {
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

/// The owners above an account, nearest first: each is the owner of the
/// one before, and all but the last are themselves under this service.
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
#[allow(non_snake_case)]
pub struct OwnerChain {
    /// At most `MAX_OWNER_STEPS` (5).
    pub owners: Vec<psibase::AccountNumber>,
    /// The auth service of the last of `owners`, which answers for the
    /// account; none: there is no such owner.
    pub authService: Option<psibase::AccountNumber>,
    /// The last of `owners` is itself owned: the chain is longer than
    /// is followed, and nobody answers for the account.
    pub more: bool,
}

// (`recursive`: the guard is this file's, as the C++ dispatch has it: an
// action refuses to be entered while another of this service runs, except
// below checkAuthSys once it has the owner that answers: that owner's auth
// service may ask this one about another account.)
#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "auth-delg", recursive = "true", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::OwnerChain;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::transact::{self, ServiceMethod};
    use psibase::*;

    static mut RUNNING: bool = false;

    struct Entered;

    fn enter() -> Entered {
        unsafe {
            if RUNNING {
                abort_message("Cannot reenter service")
            }
            RUNNING = true;
        }
        Entered
    }

    impl Drop for Entered {
        fn drop(&mut self) {
            unsafe { RUNNING = false }
        }
    }

    fn owner_of(account: AccountNumber) -> Option<AccountNumber> {
        AuthDelegateTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.owner)
    }

    fn checked_owner(account: AccountNumber) -> AccountNumber {
        match owner_of(account) {
            Some(owner) => owner,
            None => abort_message("account does not have an owning account"),
        }
    }

    /// The most owners between an account and the one whose own auth
    /// service answers for it: what the Roles query offers a person
    /// (five levels, packages/system/Roles/query-service).
    const MAX_OWNER_STEPS: usize = 5;

    fn owner_chain(account: AccountNumber) -> OwnerChain {
        let mut result = OwnerChain::default();
        let accounts = accounts::Wrapper::call();
        let mut next = owner_of(account);
        while let Some(owner) = next {
            if result.owners.len() == MAX_OWNER_STEPS {
                result.more = true;
                return result;
            }
            result.owners.push(owner);
            if !accounts.exists(owner) {
                return result;
            }
            let auth = accounts.getAuthOf(owner);
            if auth != get_service() {
                result.authService = Some(auth);
                return result;
            }
            next = owner_of(owner);
        }
        // An owner under this service with no owner of its own: nobody answers.
        result
    }

    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        let _entered = enter();
        // (The sender must have an owner: the words of that refusal are kept.)
        checked_owner(sender);
        let chain = owner_chain(sender);
        if chain.more {
            abort_message(&format!(
                "{} is owned through more than {} accounts, one above another",
                sender, MAX_OWNER_STEPS
            ));
        }
        let last = *chain.owners.last().unwrap();
        let Some(auth) = chain.authService else {
            // The chain ends at an owner nobody answers for.
            if accounts::Wrapper::call().exists(last) {
                abort_message(&format!("{} does not have an owning account", last));
            }
            abort_message(&format!("{} is not an account", last));
        };
        unsafe { RUNNING = false }
        AuthWrapper::call_to(auth).checkAuthSys(flags, last, action, claims)
    }

    #[action]
    fn ownerChain(account: AccountNumber) -> OwnerChain {
        let _entered = enter();
        owner_chain(account)
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        let _entered = enter();
        checked_owner(user);
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        let _entered = enter();
        vec![checked_owner(sender)]
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        let _entered = enter();
        authorizers.contains(&checked_owner(sender))
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        let _entered = enter();
        rejecters.contains(&checked_owner(sender))
    }

    #[action]
    fn setOwner(owner: AccountNumber) {
        let _entered = enter();
        let table = AuthDelegateTable::read_write();
        let record = table.get_index_pk().get(&owner);
        let sender = get_sender();
        if sender == owner || record.is_some_and(|record| record.owner == sender) {
            abort_message("circular ownership");
        }
        accounts::Wrapper::call().incAuthSeq(sender);
        table
            .put(&AuthDelegateRecord {
                account: sender,
                owner,
            })
            .unwrap();
    }

    // cases to consider:
    // - the account does not exist
    // - the account exists and uses AuthDelegate with another owner
    // - the account exists and uses a different auth service
    // - the account exists and uses a different auth service but there is
    //   a record in auth delegate
    #[action]
    fn newAccount(name: AccountNumber, owner: AccountNumber, mode: NewAccountMode) -> bool {
        let _entered = enter();
        let table = AuthDelegateTable::read_write();
        if matches!(mode, NewAccountMode::MatchExisting) {
            if let Some(record) = table.get_index_pk().get(&name) {
                if record.owner != owner {
                    abort_message(&format!("{} is owned by {}", name, record.owner));
                }
            }
        }
        if !accounts::Wrapper::call().exists(owner) {
            abort_message("owner account does not exist");
        }
        let created = accounts::Wrapper::call().newAccount(name, get_service(), mode);
        if created {
            table
                .put(&AuthDelegateRecord {
                    account: name,
                    owner,
                })
                .unwrap();
        }
        created
    }

    /// The auth service of shared accounts (packages/system/MultiAuth).
    const SHARED_ACCOUNTS: AccountNumber = account!("auth-multi");
    /// The most actions one `actAs` holds: what the supervisor carries in
    /// one send (`MAX_ACTIONS`, packages/user/Supervisor/ui/src/host/roles-wire.ts).
    const MAX_ACT_AS_ACTIONS: usize = 16;
    /// The most accounts one `ownedBy` answers.
    const MAX_OWNED_ANSWERED: usize = 64;

    #[action]
    fn actAs(account: AccountNumber, actions: Vec<Action>) {
        let _entered = enter();
        let sender = get_sender();
        if actions.is_empty() {
            abort_message("nothing to send");
        }
        if actions.len() > MAX_ACT_AS_ACTIONS {
            abort_message(&format!(
                "too many actions (at most {})",
                MAX_ACT_AS_ACTIONS
            ));
        }
        if actions.iter().any(|action| action.sender != account) {
            abort_message(&format!("every action must be sent as {}", account));
        }
        let transact = transact::Wrapper::call();
        if !transact.isTransaction() {
            abort_message("this action must be part of a signed transaction");
        }
        let claims = transact.getTransaction().claims;
        // An action sent as the account may come back to this service (its
        // owner may itself be owned; it may give the account away).
        unsafe { RUNNING = false }
        for action in actions {
            // Read for each action: one before it may have changed any of it.
            let owner = checked_owner(account);
            if sender != owner {
                abort_message(&format!("{} is owned by {}", account, owner));
            }
            if accounts::Wrapper::call().getAuthOf(account) != get_service() {
                abort_message(&format!("{} is no longer an owned account", account));
            }
            let owner_auth = accounts::Wrapper::call().getAuthOf(owner);
            // A shared account sends what its members approved in a transaction
            // that carries no key of theirs: the question below has no answer there.
            if owner_auth == SHARED_ACCOUNTS {
                abort_message(&format!(
                    "{} is owned by the shared account {}; acting for it through a shared account is not built yet",
                    account, owner
                ));
            }
            // What checkAuthSys asks for a transaction sent as the account.
            let method = ServiceMethod {
                service: action.service,
                method: action.method,
            };
            if !AuthWrapper::call_to(owner_auth).checkAuthSys(0, owner, method, claims.clone()) {
                abort_message(&format!(
                    "the owner's authorization does not cover {}::{}",
                    action.service, action.method
                ));
            }
            transact.runAs(action, Vec::new());
        }
    }

    #[action]
    fn mayAct(role: AccountNumber, person: AccountNumber) -> u8 {
        let _entered = enter();
        if owner_of(role) != Some(person) {
            return 0;
        }
        let accounts = accounts::Wrapper::call();
        if !accounts.exists(role) || accounts.getAuthOf(role) != get_service() {
            return 0;
        }
        3
    }

    #[action]
    fn ownedBy(owner: AccountNumber, from: AccountNumber, most: u16) -> Vec<AccountNumber> {
        let _entered = enter();
        AuthDelegateTable::read()
            .get_index_by_owner()
            .range((owner, from)..=(owner, AccountNumber::MAX))
            .take((most as usize).min(MAX_OWNED_ANSWERED))
            .map(|row| row.account)
            .collect()
    }

    #[action]
    fn getOwner(owner: AccountNumber) -> Option<AccountNumber> {
        let _entered = enter();
        owner_of(owner)
    }

    #[action]
    fn checkOwner(owner: AccountNumber) -> AccountNumber {
        let _entered = enter();
        checked_owner(owner)
    }
}
