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

// (`recursive`: the guard is this file's, as the C++ dispatch has it: an
// action refuses to be entered while another of this service runs, except
// below checkAuthSys once it has its owner: an owner may itself be owned.)
#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "auth-delg", recursive = "true", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::auth_delegate::AuthDelegateUi;
    use psibase::services::transact::auth_interface::{AuthWrapper, OWNER_FLAG};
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

    /// The row of `account` now names `owner`: told to the account, to the
    /// owner, and to the owner the row named before (each once).
    fn owner_set(account: AccountNumber, owner: AccountNumber, before: Option<AccountNumber>) {
        let before = before.unwrap_or(AccountNumber::new(0));
        AuthDelegateUi::OwnerSet { account, owner }.emit(&each_once(&[account, owner, before]));
    }

    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        let _entered = enter();
        let owner = checked_owner(sender);
        unsafe { RUNNING = false }
        // FORWARDING KEEPS THE LEVEL (gofractally/psibase#2593): the owning
        // account is asked as the transaction service asks an account.
        //
        // Asked as an owner: the owning account's owner, as an owner (its
        // manager, where it set no owner).
        if flags & OWNER_FLAG != 0 {
            let auth = accounts::Wrapper::call().getOwnerOf(owner);
            return AuthWrapper::call_to(auth).checkAuthSys(flags, owner, action, claims);
        }
        // Asked as a manager: the owning account's manager; only after its
        // no, the owning account's owner, if it set one, as an owner.
        let auth = accounts::Wrapper::call().getAuthOf(owner);
        if AuthWrapper::call_to(auth).checkAuthSys(flags, owner, action.clone(), claims.clone()) {
            return true;
        }
        match accounts::Wrapper::call().getOwnerRow(owner) {
            Some(owners_owner) => AuthWrapper::call_to(owners_owner).checkAuthSys(
                flags | OWNER_FLAG,
                owner,
                action,
                claims,
            ),
            None => false,
        }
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
        // (read for the event: the owner that sees the account go)
        let before = table.get_index_pk().get(&sender).map(|row| row.owner);
        table
            .put(&AuthDelegateRecord {
                account: sender,
                owner,
            })
            .unwrap();
        // (the owner it has already: counted, nobody told)
        if before != Some(owner) {
            owner_set(sender, owner, before);
        }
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
            // (an account that did not exist had no row)
            owner_set(name, owner, None);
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
