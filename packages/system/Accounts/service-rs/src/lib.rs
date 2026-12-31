//! The `accounts` service: the accounts of the chain, their auth services,
//! their transaction sequences, their owners, and who decides for each. The
//! C++ form is `../../src/Accounts.cpp`; what it lacks of this one is listed
//! at its top (`TODO(cpp-catch-up)`).

#[psibase::service_tables]
#[allow(non_snake_case)]
pub mod tables {
    use psibase::*;

    #[table(name = "AccountsStatusTable", index = 0)]
    #[derive(
        Debug,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AccountsStatus {
        pub totalAccounts: u32,
    }
    impl AccountsStatus {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "AccountTable", index = 1)]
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
    pub struct Account {
        pub accountNum: AccountNumber,
        pub authService: AccountNumber,
        pub authSequence: u64,
        pub txSequence: u32,
        pub fullName: u128,
        pub state: u8,
    }
    impl Account {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.accountNum
        }
    }

    // Table 2, where the C++ form (`Accounts.hpp`) still has its
    // FrozenTable: that table goes when the C++ form follows the hold, and
    // this one takes the number there. Table 3 is the name index
    // (`open_name_index`).
    #[table(name = "OwnerTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OwnerRecord {
        pub account: AccountNumber,
        pub ownerSequence: u64,
        pub owner: psibase::services::accounts::Owner,
    }
    impl OwnerRecord {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }
}

/// The UI events (`Accounts.hpp`, `AuthSeqMoved`).
pub mod ui {
    use psibase::services::accounts::Owner;
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum AccountsUi {
        /// `account`'s `authSequence` MOVED (gofractally/psibase#3381).
        /// Emitted once by each write that moves it, in the transaction
        /// that moves it, to the account alone: the moment at which
        /// every sign-in of the account made before it ends. It names
        /// the account and carries nothing else. Bit 3: bits 0 to 2 are
        /// left to the events of gofractally/psibase#2593.
        #[bit(3)]
        AuthSeqMoved { account: AccountNumber },
        /// `account`'s owner CHANGED: `owner` is its owner from here on
        /// and `ownerSequence` the number of this change. `cause`:
        /// `OWNER_CREATED` or `OWNER_CLAIMED`. Emitted once by the write
        /// of the owner, to the account alone; the history event
        /// `ownerChanged` records the same members.
        #[bit(4)]
        OwnerChanged {
            account: AccountNumber,
            ownerSequence: u64,
            owner: Option<Owner>,
            cause: u8,
        },
    }
}

#[allow(non_snake_case, unused_variables)]
#[psibase::service(
    name = "accounts",
    tables = "tables",
    ui_events = "crate::ui::AccountsUi"
)]
pub mod service {
    use crate::tables::*;
    use psibase::services::accounts::{
        NewAccountMode, Owner, Ownership, HELD, OWNER_CLAIMED, OWNER_CREATED,
    };
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::transact::ServiceMethod;
    use psibase::*;

    const MIN_ALLOWED_ACCOUNT_LENGTH: usize = 8;
    const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
    const TRANSACT: AccountNumber = account!("transact");
    const NOT_AN_AUTH_SERVICE: &str = "accounts cannot be an account's auth service";
    const NOT_A_CHECKER: &str =
        "the owner's key must name the code a verifier allowed for its type holds now";

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn does_not_exist(account: AccountNumber) -> ! {
        abort_message(&format!("account {} does not exist", account))
    }

    fn is_held(account: AccountNumber) -> ! {
        abort_message(&format!(
            "{} is held: nothing can be done as it until the hold is released",
            account
        ))
    }

    fn not_while_held(account: AccountNumber) {
        let row = AccountTable::read().get_index_pk().get(&account);
        if row.is_some_and(|row| row.state & HELD != 0) {
            is_held(account)
        }
    }

    fn decider_of(row: &Account) -> AccountNumber {
        if row.state & HELD != 0 {
            SERVICE
        } else {
            row.authService
        }
    }

    // Names approved by preapproveAcc. Never cleared: a name stays approved
    // for as long as this instance lives (a transaction), for any sender.
    static mut PREAPPROVED: Vec<AccountNumber> = Vec::new();

    #[allow(static_mut_refs)]
    fn preapproved() -> &'static mut Vec<AccountNumber> {
        unsafe { &mut PREAPPROVED }
    }

    // Keep in sync with AccountIndex.hpp. Write only at creation, so
    // sequence and authorization updates never touch the name index.
    fn open_name_index() -> KvHandle {
        let prefix = psio::to_key(&(SERVICE, 3u16, 0u8));
        KvHandle::new(DbId::Service, &prefix, KvMode::ReadWrite)
    }

    fn name_key(base: &str, sub: u8) -> Vec<u8> {
        let mut key = Vec::with_capacity(18);
        for chunk in base.as_bytes().chunks(3) {
            let mut word = 0u16;
            for i in 0..3 {
                word *= 38;
                word += match chunk.get(i) {
                    Some(b'-') => 1,
                    Some(c @ b'0'..=b'9') => u16::from(c - b'0') + 2,
                    Some(c @ b'a'..=b'z') => u16::from(c - b'a') + 12,
                    _ => 0,
                };
            }
            key.extend_from_slice(&word.to_be_bytes());
        }
        if sub != 0 {
            key.extend_from_slice(&[0, sub]);
        }
        key
    }

    // Check the numeric ID first. An insert-only write to the spelling
    // index fails even when the existing key has an empty value.
    fn reserve_name(names: &KvHandle, key: &[u8]) {
        check(
            kv_put_new_bytes(names, key, &[]),
            "account name already exists",
        );
    }

    #[action]
    fn init() {
        let status_table = AccountsStatusTable::read_write();
        let account_table = AccountTable::read_write();
        if status_table.get_index_pk().get(&()).is_some() {
            return;
        }

        // Every account that has code, in the order of the code table
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let names = open_name_index();
        let lower = psio::to_key(&(CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX));
        let mut upper = lower.clone();
        *upper.last_mut().unwrap() += 1;
        let mut total = 0u32;
        let mut from = lower.clone();
        let mut flags = 0;
        loop {
            let found = kv_scan(&native, &from, &upper, flags, 64, 0);
            for key in &found.keys.0 {
                check(
                    key.0.len() == lower.len() + 8,
                    "not a key of the code table",
                );
                let mut account = [0u8; 8];
                account.copy_from_slice(&key.0[lower.len()..]);
                let id = AccountNumber::new(u64::from_be_bytes(account));
                let base = id.base().to_string();
                check(
                    is_account_name(&base)
                        && AccountNumber::from_exact(&base).ok() == Some(id.base()),
                    "genesis service requires a directly encoded account name",
                );
                check(
                    account_table.get_index_pk().get(&id).is_none(),
                    "account already exists",
                );
                reserve_name(&names, &name_key(&base, id.subaccount().0));
                account_table
                    .put(&Account {
                        accountNum: id,
                        authService: AUTH_DELEGATE,
                        authSequence: 0,
                        txSequence: 0,
                        fullName: pack_account_name(&base),
                        state: 0,
                    })
                    .unwrap();
                total += 1;
            }
            match found.keys.0.last() {
                Some(last) if found.more => {
                    from = last.0.clone();
                    flags = native_raw::SCAN_LOWER_EXCLUDED;
                }
                _ => break,
            }
        }
        status_table
            .put(&AccountsStatus {
                totalAccounts: total,
            })
            .unwrap();
    }

    #[action]
    fn preapproveAcc(name: AccountNumber) {
        if name.is_subaccount() {
            if get_sender() != name.base() {
                abort_message(&format!(
                    "subaccount {} can only be created by {}",
                    name,
                    name.base()
                ));
            }
        } else if name.is_hashed() || name.to_string().starts_with("x-") {
            check(
                get_sender() == get_service(),
                "The 'x-' account prefix is reserved for infrastructure providers",
            );
        } else {
            // The service itself and nobody else: no account has this by
            // its name (gofractally/psibase#3441).
            check(get_sender() == get_service(), "unauthorized");
        }
        preapproved().push(name);
    }

    fn base_spelling(name: AccountNumber) -> String {
        if name.is_hashed() && name.is_subaccount() {
            let Some(parent) = AccountTable::read().get_index_pk().get(&name.base()) else {
                abort_message("unknown primary account")
            };
            unpack_account_name(parent.fullName)
        } else {
            name.base().to_string()
        }
    }

    #[action]
    fn newAccount(name: AccountNumber, authService: AccountNumber, mode: NewAccountMode) -> bool {
        create_account(name, authService, mode, base_spelling(name))
    }

    #[action]
    fn newOwned(
        name: AccountNumber,
        authService: AccountNumber,
        mode: NewAccountMode,
        owner: Claim,
    ) -> bool {
        let owner = Owner::Key(owner);
        if create_account(name, authService, mode, base_spelling(name)) {
            first_owner(name, owner, OWNER_CREATED);
            return true;
        }
        let same_owner = || owner_record(name).is_some_and(|record| record.owner == owner);
        if mode == NewAccountMode::MatchExisting && !same_owner() {
            abort_message("account already exists");
        }
        false
    }

    #[action]
    fn newNamed(name: String, authService: AccountNumber, mode: NewAccountMode) -> bool {
        check(is_account_name(&name), "invalid account name");
        let id = AccountNumber::from_exact(&name).unwrap();
        create_account(id, authService, mode, name)
    }

    fn create_account(
        name: AccountNumber,
        authService: AccountNumber,
        mode: NewAccountMode,
        str_name: String,
    ) -> bool {
        let status_table = AccountsStatusTable::read_write();
        let account_table = AccountTable::read_write();
        let account_index = account_table.get_index_pk();

        let Some(mut status) = status_table.get_index_pk().get(&()) else {
            abort_message("not started")
        };

        let full_name = pack_account_name(&str_name);
        check(
            full_name != 0 && AccountNumber::from_exact(&str_name).ok() == Some(name.base()),
            "invalid account name",
        );
        if !preapproved().contains(&name) {
            if name.is_subaccount() {
                check(
                    get_sender() == name.base(),
                    "Subaccounts can only be created by the primary account",
                );
            } else if get_sender() != SERVICE {
                check(
                    !str_name.starts_with("x-"),
                    "The 'x-' account prefix is reserved for infrastructure providers",
                );
                if str_name.len() < MIN_ALLOWED_ACCOUNT_LENGTH {
                    abort_message(&format!(
                        "account name must be at least {} characters: {}",
                        MIN_ALLOWED_ACCOUNT_LENGTH, str_name
                    ));
                }
            }
        }

        let names = open_name_index();
        let key = name_key(&str_name, name.subaccount().0);
        if let Some(existing) = account_index.get(&name) {
            check(
                existing.accountNum == name && existing.fullName == full_name,
                "account number collision",
            );
            // The full size is returned even at an offset past the end.
            check(
                kv_get_into(&names, &key, &mut [0], u32::MAX) == Some(0),
                "invalid account name index",
            );
            if mode == NewAccountMode::RequireNew
                || mode == NewAccountMode::MatchExisting && existing.authService != authService
            {
                abort_message("account already exists");
            }
            return false;
        }
        check(authService != SERVICE, NOT_AN_AUTH_SERVICE);
        check(
            account_index.get(&authService).is_some(),
            "unknown auth service",
        );
        reserve_name(&names, &key);

        account_table
            .put(&Account {
                accountNum: name,
                authService,
                authSequence: 0,
                txSequence: 0,
                fullName: full_name,
                state: 0,
            })
            .unwrap();

        status.totalAccounts += 1;
        status_table.put(&status).unwrap();
        true
    }

    fn owner_record(account: AccountNumber) -> Option<OwnerRecord> {
        OwnerTable::read().get_index_pk().get(&account)
    }

    fn first_owner(account: AccountNumber, owner: Owner, cause: u8) {
        if account.is_subaccount() {
            abort_message(&format!(
                "{} is a sub-account: it takes no owner; its parent's owner acts through the parent",
                account
            ));
        }
        let Owner::Key(key) = &owner;
        let claims = psibase::services::transact::Wrapper::call()
            .getTransaction()
            .claims;
        check(
            claims.contains(key),
            "the owner's key is not among the claims of the transaction: a key becomes an owner in a transaction it signs",
        );
        let Some(code) = allowed_verifiers(&key.rawData)
            .iter()
            .filter_map(|verifier| checker_code(*verifier))
            .find(|code| code.codeHash == key.verifier)
        else {
            abort_message(NOT_A_CHECKER)
        };
        hold_checker_code(&code);
        let record = OwnerRecord {
            account,
            ownerSequence: 1,
            owner,
        };
        OwnerTable::read_write().put(&record).unwrap();
        let owner = Some(record.owner);
        Wrapper::emit()
            .history()
            .ownerChanged(account, record.ownerSequence, owner.clone(), cause);
        crate::ui::AccountsUi::OwnerChanged {
            account,
            ownerSequence: record.ownerSequence,
            owner,
            cause,
        }
        .emit(&[account]);
    }

    #[action]
    fn claimOwner(owner: Claim) {
        let account = get_sender();
        not_while_held(account);
        if owner_record(account).is_some() {
            abort_message(&format!(
                "{} has an owner: only an account with no owner takes one",
                account
            ));
        }
        first_owner(account, Owner::Key(owner), OWNER_CLAIMED);
    }

    #[action]
    fn ownerOf(account: AccountNumber) -> Ownership {
        match owner_record(account) {
            Some(record) => Ownership {
                owner: Some(record.owner),
                ownerSequence: record.ownerSequence,
            },
            None => Ownership {
                owner: None,
                ownerSequence: 0,
            },
        }
    }

    #[action]
    fn ownerAuth(account: AccountNumber, claims: Vec<Claim>) {
        not_while_held(account);
        let Some(record) = owner_record(account) else {
            abort_message(&format!(
                "{} has no owner: nothing is done as its owner",
                account
            ))
        };
        let Owner::Key(key) = &record.owner;
        if !claims.contains(key) {
            abort_message(&format!(
                "the transaction does not carry the claim of the owner's key of {}",
                account
            ));
        }
    }

    fn assign_auth(name: AccountNumber, auth_service: AccountNumber) {
        let account_table = AccountTable::read_write();
        let Some(mut account) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };

        check(auth_service != SERVICE, NOT_AN_AUTH_SERVICE);
        AuthWrapper::call_to(auth_service).canAuthUserSys(name);

        account.authService = auth_service;
        account.authSequence += 1;
        account_table.put(&account).unwrap();
        auth_seq_moved(name);
    }

    /// Says that the account's `authSequence` moved: at every write that
    /// moves it, and nowhere else.
    fn auth_seq_moved(account: AccountNumber) {
        crate::ui::AccountsUi::AuthSeqMoved { account }.emit(&[account]);
    }

    #[action]
    fn setAuthServ(authService: AccountNumber) {
        assign_auth(get_sender(), authService);
    }

    #[action]
    fn getAccount(name: AccountNumber) -> Option<Account> {
        AccountTable::read().get_index_pk().get(&name)
    }

    #[action]
    fn getAuthOf(account: AccountNumber) -> AccountNumber {
        match AccountTable::read().get_index_pk().get(&account) {
            Some(row) => row.authService,
            None => does_not_exist(account),
        }
    }

    #[action]
    fn decider(account: AccountNumber) -> AccountNumber {
        match AccountTable::read().get_index_pk().get(&account) {
            Some(row) => decider_of(&row),
            None => does_not_exist(account),
        }
    }

    #[action]
    fn useTxSeq(account: AccountNumber, sequence: u32) -> AccountNumber {
        check(
            get_sender() == TRANSACT,
            "only transact may use a transaction sequence",
        );
        let account_table = AccountTable::read_write();
        let Some(mut row) = account_table.get_index_pk().get(&account) else {
            does_not_exist(account)
        };
        if sequence <= row.txSequence {
            abort_message(&format!(
                "transaction sequence {} is not above the last of {}, {}: this or a later transaction of the account was applied",
                sequence, account, row.txSequence
            ));
        }
        row.txSequence = sequence;
        account_table.put(&row).unwrap();
        decider_of(&row)
    }

    #[action]
    fn incAuthSeq(name: AccountNumber) {
        let account_table = AccountTable::read_write();
        if let Some(mut row) = account_table.get_index_pk().get(&name) {
            if row.authService == get_sender() {
                row.authSequence += 1;
                account_table.put(&row).unwrap();
                auth_seq_moved(name);
            }
        }
    }

    // SIGNING OUT EVERYWHERE: the sender's own number, by one. A sign-in's
    // token is held to the number, so every sign-in of the account made
    // before this ends. No argument: nobody moves another account's
    // number by it.
    #[action]
    fn signOut() {
        let name = get_sender();
        let account_table = AccountTable::read_write();
        let Some(mut row) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };
        row.authSequence += 1;
        account_table.put(&row).unwrap();
        auth_seq_moved(name);
    }

    #[action]
    fn exists(name: AccountNumber) -> bool {
        AccountTable::read().get_index_pk().get(&name).is_some()
    }

    #[action]
    fn freeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        check(get_sender() == SERVICE, "unauthorized");
        let rows = AccountTable::read_write();
        for account in accounts {
            let Some(mut row) = rows.get_index_pk().get(&account) else {
                does_not_exist(account)
            };
            if row.state & HELD == 0 {
                row.state |= HELD;
                rows.put(&row).unwrap();
                Wrapper::emit().history().froze(account, memo.clone());
            }
        }
    }

    #[action]
    fn unfreeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        check(get_sender() == SERVICE, "unauthorized");
        let rows = AccountTable::read_write();
        for account in accounts {
            if let Some(mut row) = rows.get_index_pk().get(&account) {
                if row.state & HELD != 0 {
                    row.state &= !HELD;
                    rows.put(&row).unwrap();
                    Wrapper::emit().history().unfroze(account, memo.clone());
                }
            }
        }
    }

    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        if get_sender() == TRANSACT {
            is_held(sender)
        }
        false
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        abort_message(NOT_AN_AUTH_SERVICE);
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        Vec::new()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        false
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        false
    }

    #[event(history)]
    fn froze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn unfroze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn ownerChanged(account: AccountNumber, ownerSequence: u64, owner: Option<Owner>, cause: u8) {}
}
