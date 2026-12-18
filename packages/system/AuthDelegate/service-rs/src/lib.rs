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

    /// The roles registry (`roles`, packages/system/Roles), where every
    /// auth service says who may act as an account, one layer
    /// (gofractally/psibase#2536, #2593). Here that is the owner, at the
    /// registry's highest level (3, approve).
    const ROLES: AccountNumber = account!("roles");
    const MAY_APPROVE: u8 = 3;

    /// `account` names `owner` its owner now, and named `before` until
    /// now. Nothing is told on a chain that has no registry.
    ///
    /// TO MOVE: an account names its owner without any act of the owner.
    /// Ownership is to take effect only when the new owner accepts it
    /// (ruled, not built): the telling of the new owner then goes to that
    /// action, and stays here only for the one that is replaced.
    fn publish_owner(account: AccountNumber, owner: AccountNumber, before: Option<AccountNumber>) {
        if before == Some(owner) {
            return;
        }
        let code = kv_get::<CodeRow, _>(
            &KvHandle::new(DbId::Native, &[], KvMode::Read),
            &code_key(ROLES),
        )
        .unwrap();
        if !code.is_some_and(|code| code.codeHash != Checksum256::default()) {
            return;
        }
        let tell = |user: AccountNumber, level: u8| {
            psibase::call_or_abort(
                get_service(),
                ROLES,
                MethodNumber::from("tell"),
                &psio::to_pssz(&(user, account, level)),
                0,
            );
        };
        if let Some(before) = before {
            tell(before, 0);
        }
        tell(owner, MAY_APPROVE);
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
        // Who owns the sender here is the sender's owner's to change
        // (gofractally/psibase#2593), in whichever of its slots this
        // service sits.
        transact::require_owner_authority();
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
        publish_owner(sender, owner, before);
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
            publish_owner(name, owner, None);
        }
        created
    }

    /// The most accounts one `ownedBy` answers.
    const MAX_OWNED_ANSWERED: usize = 64;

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
