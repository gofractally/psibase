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
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::transact::ServiceMethod;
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
        let auth = accounts::Wrapper::call().getAuthOf(owner);
        AuthWrapper::call_to(auth).checkAuthSys(flags, owner, action, claims)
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
            table
                .put(&AuthDelegateRecord {
                    account: name,
                    owner,
                })
                .unwrap();
        }
        created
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
