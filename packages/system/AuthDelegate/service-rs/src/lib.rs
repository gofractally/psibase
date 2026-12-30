//! The `auth-delg` service: an account's authority is its owner's. The
//! Rust form of `../../src/AuthDelegate.cpp`: the same table, rows, order
//! of checks and texts, except what that file marks `TODO(cpp-catch-up)`.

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

    /// `signedIn`: the account whose sign-in the request carries, where a
    /// node's gateway asks; otherwise none.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
        signedIn: Option<AccountNumber>,
    ) -> bool {
        let _entered = enter();
        let owner = checked_owner(sender);
        unsafe { RUNNING = false }
        let auth = accounts::Wrapper::call().decider(owner);
        // The owner's service decides, with what a node's gateway added to
        // the question as it came: `flags` whole and the sign-in.
        AuthWrapper::call_to(auth).checkAuthSys(flags, owner, action, claims, signedIn)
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
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        let _entered = enter();
        let owner = checked_owner(sender);
        if authorizers.contains(&owner) {
            return true;
        }
        // The account itself stands behind the question (it accepted a
        // staged transaction): whatever it sends is its owner's, so its
        // acceptance is its owner's acceptance, and the owner's service
        // says whether that is enough for this action
        // (gofractally/psibase#2666).
        if !authorizers.contains(&sender) {
            return false;
        }
        unsafe { RUNNING = false }
        let auth = accounts::Wrapper::call().decider(owner);
        AuthWrapper::call_to(auth).isAuthSys(owner, vec![owner], method)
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
        let sender = get_sender();
        // No ring of owners, of any length: follow the owners from
        // `owner`; the sender must not be among them. (A chain here has
        // no ring in it, since none is ever let in, so the walk ends.)
        let mut next = Some(owner);
        while let Some(account) = next {
            if account == sender {
                abort_message("circular ownership");
            }
            next = table
                .get_index_pk()
                .get(&account)
                .map(|record| record.owner);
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
    //
    // A NUMBERED NAME OF THIS SERVICE'S OWN (`auth-delg+1` to
    // `auth-delg+255`) IS NOT MADE HERE: refused in the words `accounts`
    // has for a numbered name. One that is an account already is met as
    // any account that exists (an install of this service's package asks
    // for its query service, `auth-delg+1`, each time).
    #[action]
    fn newAccount(name: AccountNumber, owner: AccountNumber, mode: NewAccountMode) -> bool {
        let _entered = enter();
        create_account(name, None, owner, mode)
    }

    #[action]
    fn newNamed(name: String, owner: AccountNumber, mode: NewAccountMode) -> bool {
        let _entered = enter();
        let id = AccountNumber::from_exact(&name).unwrap_or_default();
        if !is_account_name(&name) || !id.is_hashed() {
            abort_message("expected a hashed account name");
        }
        create_account(id, Some(name), owner, mode)
    }

    fn create_account(
        name: AccountNumber,
        spelling: Option<String>,
        owner: AccountNumber,
        mode: NewAccountMode,
    ) -> bool {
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
        let created = match spelling {
            Some(text) => accounts::Wrapper::call().newNamed(text, get_service(), mode),
            None => accounts::Wrapper::call().newAccount(name, get_service(), mode),
        };
        if created {
            // A numbered name is its base's to make: `accounts` asks that
            // the sender be the base (or that the base approved the name
            // before), and the sender it saw just now is this service. So
            // a numbered name of this service's own was made for whoever
            // asked. It is nobody's to make here: the account is undone
            // with everything else. (This service cannot see an approval,
            // so an approved one is refused too.)
            if name.is_subaccount() && name.base() == get_service() {
                abort_message("Subaccounts can only be created by the primary account");
            }
            // No ring of owners (an account may have named `name` its
            // owner before it existed).
            let mut next = Some(owner);
            while let Some(account) = next {
                if account == name {
                    abort_message("circular ownership");
                }
                next = table
                    .get_index_pk()
                    .get(&account)
                    .map(|record| record.owner);
            }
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
            let owner_auth = accounts::Wrapper::call().decider(owner);
            // A shared account sends what its members approved in a transaction
            // that carries no key of theirs: the question below has no answer there.
            if owner_auth == SHARED_ACCOUNTS {
                abort_message(&format!(
                    "{} is owned by the shared account {}; acting for it through a shared account is not built yet",
                    account, owner
                ));
            }
            // What checkAuthSys asks for a transaction sent as the account.
            // No gateway asks here and no sign-in is passed on: the sender
            // of this action is the owner, whose own service was asked
            // with them when the transaction came in.
            let method = ServiceMethod {
                service: action.service,
                method: action.method,
            };
            if !AuthWrapper::call_to(owner_auth).checkAuthSys(
                0,
                owner,
                method,
                claims.clone(),
                None,
            ) {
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
