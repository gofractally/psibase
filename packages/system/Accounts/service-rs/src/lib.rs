//! The `accounts` service: the accounts of the chain, their auth services
//! (a manager, and an owner where one is set) and their transaction
//! sequences. The Rust form of
//! `../../src/Accounts.cpp`: the same tables, rows, order of checks and
//! texts.

#[psibase::service_tables]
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
    }
    impl Account {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.accountNum
        }
    }

    #[table(name = "FrozenTable", index = 2)]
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
    pub struct FrozenAccount {
        pub account: AccountNumber,
        pub authService: AccountNumber,
    }
    impl FrozenAccount {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// The owner of an account, where one is set (gofractally/psibase#2593)
    #[table(name = "OwnerTable", index = 3)]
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
    pub struct AccountOwner {
        pub account: AccountNumber,
        pub authService: AccountNumber,
    }
    impl AccountOwner {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// The owner of an account that is frozen, to restore on unfreeze: a
    /// row only for an account that had an owner row when it was frozen
    #[table(name = "FrozenOwnerTable", index = 4)]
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
    pub struct FrozenOwner {
        pub account: AccountNumber,
        pub authService: AccountNumber,
    }
    impl FrozenOwner {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }
}

#[allow(non_snake_case)]
#[psibase::service(name = "accounts", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::services::accounts::{AccountsUi, NewAccountMode};
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::*;

    const MIN_ALLOWED_ACCOUNT_LENGTH: usize = 8;
    const AUTH_NONE: AccountNumber = account!("auth-none");
    const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
    const TRANSACT: AccountNumber = account!("transact");

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn does_not_exist(account: AccountNumber) -> ! {
        abort_message(&format!("account {} does not exist", account))
    }

    // Names approved by preapproveAcc. Never cleared: a name stays approved
    // for as long as this instance lives (a transaction), for any sender.
    static mut PREAPPROVED: Vec<AccountNumber> = Vec::new();

    #[allow(static_mut_refs)]
    fn preapproved() -> &'static mut Vec<AccountNumber> {
        unsafe { &mut PREAPPROVED }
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
                account_table
                    .put(&Account {
                        accountNum: AccountNumber::new(u64::from_be_bytes(account)),
                        authService: AUTH_DELEGATE,
                        authSequence: 0,
                        txSequence: 0,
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
        } else if name.to_string().starts_with("x-") {
            check(
                get_sender() == get_service(),
                "The 'x-' account prefix is reserved for infrastructure providers",
            );
        } else {
            check(
                get_sender() == get_service() || get_sender() == account!("namemarket"),
                "unauthorized",
            );
        }
        preapproved().push(name);
    }

    #[action]
    fn newAccount(name: AccountNumber, authService: AccountNumber, mode: NewAccountMode) -> bool {
        let status_table = AccountsStatusTable::read_write();
        let account_table = AccountTable::read_write();
        let account_index = account_table.get_index_pk();

        let Some(mut status) = status_table.get_index_pk().get(&()) else {
            abort_message("not started")
        };

        let str_name = name.to_string();
        check(name.value != 0, "invalid account name");
        check(
            !str_name.ends_with('-'),
            "account name must not end in a hyphen",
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

        // Check compression roundtrip
        check(
            str_name
                .parse::<AccountNumber>()
                .map_or(0, |again| again.value)
                != 0,
            "invalid account name",
        );

        if let Some(existing) = account_index.get(&name) {
            if mode == NewAccountMode::RequireNew
                || mode == NewAccountMode::MatchExisting && existing.authService != authService
            {
                abort_message("account already exists");
            }
            return false;
        }
        check(
            account_index.get(&authService).is_some(),
            "unknown auth service",
        );

        account_table
            .put(&Account {
                accountNum: name,
                authService,
                authSequence: 0,
                txSequence: 0,
            })
            .unwrap();

        status.totalAccounts += 1;
        status_table.put(&status).unwrap();
        // To the account and to whoever sent this (once, if they are one)
        AccountsUi::Created {
            account: name,
            manager: authService,
        }
        .emit(&each_once(&[name, get_sender()]));
        true
    }

    fn assign_auth(name: AccountNumber, auth_service: AccountNumber) {
        let account_table = AccountTable::read_write();
        let Some(mut account) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };

        AuthWrapper::call_to(auth_service).canAuthUserSys(name);

        // (the manager it has already: counted, nobody told)
        let same = account.authService == auth_service;
        account.authService = auth_service;
        account.authSequence += 1;
        account_table.put(&account).unwrap();
        if !same {
            AccountsUi::ManagerSet {
                account: name,
                manager: auth_service,
            }
            .emit(&[name]);
        }
    }

    #[action]
    fn setManager(authService: AccountNumber) {
        // The owner's to do, however the action reached this service: also
        // when the account's own code sends it (gofractally/psibase#2593).
        psibase::services::transact::require_owner_authority();
        assign_auth(get_sender(), authService);
    }

    #[action]
    fn setOwner(authService: AccountNumber) {
        // The owner's to do, however the action reached this service: also
        // when the account's own code sends it (gofractally/psibase#2593).
        psibase::services::transact::require_owner_authority();
        let name = get_sender();
        let account_table = AccountTable::read_write();
        let Some(mut account) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };

        AuthWrapper::call_to(authService).canAuthUserSys(name);

        // (read for the event: the owner it has already is told to nobody)
        let owners = OwnerTable::read_write();
        let before = owners.get_index_pk().get(&name);
        owners
            .put(&AccountOwner {
                account: name,
                authService,
            })
            .unwrap();
        account.authSequence += 1;
        account_table.put(&account).unwrap();
        if before.is_none_or(|before| before.authService != authService) {
            AccountsUi::OwnerSet {
                account: name,
                owner: Some(authService),
            }
            .emit(&[name]);
        }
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
    fn getOwnerOf(account: AccountNumber) -> AccountNumber {
        let manager = match AccountTable::read().get_index_pk().get(&account) {
            Some(row) => row.authService,
            None => does_not_exist(account),
        };
        match OwnerTable::read().get_index_pk().get(&account) {
            Some(owner) => owner.authService,
            None => manager,
        }
    }

    #[action]
    fn getOwnerRow(account: AccountNumber) -> Option<AccountNumber> {
        OwnerTable::read()
            .get_index_pk()
            .get(&account)
            .map(|owner| owner.authService)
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
        row.authService
    }

    #[action]
    fn incAuthSeq(name: AccountNumber) {
        let account_table = AccountTable::read_write();
        let Some(mut row) = account_table.get_index_pk().get(&name) else {
            return;
        };
        let is_slot = row.authService == get_sender()
            || OwnerTable::read_write()
                .get_index_pk()
                .get(&name)
                .is_some_and(|owner| owner.authService == get_sender());
        if is_slot {
            row.authSequence += 1;
            account_table.put(&row).unwrap();
        }
    }

    #[action]
    fn exists(name: AccountNumber) -> bool {
        AccountTable::read().get_index_pk().get(&name).is_some()
    }

    #[action]
    fn freeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        check(get_sender() == SERVICE, "unauthorized");
        let frozen = FrozenTable::read_write();
        let rows = AccountTable::read_write();
        let owners = OwnerTable::read_write();
        let frozen_owners = FrozenOwnerTable::read_write();
        for account in accounts {
            let previous = match rows.get_index_pk().get(&account) {
                Some(row) => row.authService,
                None => does_not_exist(account),
            };
            if frozen.get_index_pk().get(&account).is_none() {
                frozen
                    .put(&FrozenAccount {
                        account,
                        authService: previous,
                    })
                    .unwrap();
                if let Some(owner) = owners.get_index_pk().get(&account) {
                    frozen_owners
                        .put(&FrozenOwner {
                            account,
                            authService: owner.authService,
                        })
                        .unwrap();
                    owners.remove(&owner);
                    AccountsUi::OwnerSet {
                        account,
                        owner: None,
                    }
                    .emit(&[account]);
                }
                assign_auth(account, AUTH_NONE);
                Wrapper::emit().history().froze(account, memo.clone());
            }
        }
    }

    #[action]
    fn unfreeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        check(get_sender() == SERVICE, "unauthorized");
        let frozen = FrozenTable::read_write();
        let owners = OwnerTable::read_write();
        let frozen_owners = FrozenOwnerTable::read_write();
        for account in accounts {
            if let Some(saved) = frozen.get_index_pk().get(&account) {
                assign_auth(account, saved.authService);
                if let Some(owner) = frozen_owners.get_index_pk().get(&account) {
                    owners
                        .put(&AccountOwner {
                            account,
                            authService: owner.authService,
                        })
                        .unwrap();
                    frozen_owners.remove(&owner);
                    AccountsUi::OwnerSet {
                        account,
                        owner: Some(owner.authService),
                    }
                    .emit(&[account]);
                }
                frozen.remove(&saved);
                Wrapper::emit().history().unfroze(account, memo.clone());
            }
        }
    }

    #[event(history)]
    fn froze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn unfroze(account: AccountNumber, memo: Option<String>) {}
}
