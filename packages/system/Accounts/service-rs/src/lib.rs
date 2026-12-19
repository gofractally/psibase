//! The `accounts` service: the accounts of the chain, their auth services
//! and their transaction sequences. The Rust form of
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

    /// The owner of an account, where one is set (gofractally/psibase#2593):
    /// the account that holds its ownership
    #[table(name = "OwnershipTable", index = 3)]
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
    pub struct Ownership {
        pub account: AccountNumber,
        pub holder: AccountNumber,
    }
    impl Ownership {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// An ownership on offer: it moves only when `to` accepts it
    #[table(name = "OwnerOfferTable", index = 4)]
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
    pub struct OwnerOffer {
        pub account: AccountNumber,
        pub to: AccountNumber,
        /// Who made the offer (the owner, or the account itself where it
        /// had none), and its authSequence then: the offer is void once
        /// that has changed.
        pub giver: AccountNumber,
        pub giverSequence: u64,
    }
    impl OwnerOffer {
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
    use psibase::services::accounts::NewAccountMode;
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
        true
    }

    fn assign_auth(name: AccountNumber, auth_service: AccountNumber) {
        let account_table = AccountTable::read_write();
        let Some(mut account) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };

        AuthWrapper::call_to(auth_service).canAuthUserSys(name);

        account.authService = auth_service;
        account.authSequence += 1;
        account_table.put(&account).unwrap();
    }

    #[action]
    fn setAuthServ(authService: AccountNumber) {
        assign_auth(get_sender(), authService);
    }

    // UI events (the bits and rows of Accounts.hpp: OwnerOffered, OwnerSet)
    const OWNER_OFFERED: u64 = 1 << 2;
    const OWNER_SET: u64 = 1 << 3;

    // The rows of the two events: three accounts each (OwnerOffered:
    // account, holder, to; OwnerSet: account, previous, holder)
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct OwnerEvent {
        account: AccountNumber,
        other: AccountNumber,
        third: AccountNumber,
    }

    fn tell(event: u64, audience: [AccountNumber; 3]) {
        let mut readers: Vec<AccountNumber> = Vec::new();
        for account in audience {
            if !readers.contains(&account) {
                readers.push(account);
            }
        }
        let row = OwnerEvent {
            account: audience[0],
            other: audience[1],
            third: audience[2],
        };
        psibase::emit_ui_event(event, &readers, &psio::to_pssz(&row));
    }

    // Who may offer the ownership of `account`, and take an offer back: its
    // holder, or the account itself while it has no owner.
    fn owner_or_self(account: AccountNumber) -> AccountNumber {
        OwnershipTable::read()
            .get_index_pk()
            .get(&account)
            .map_or(account, |row| row.holder)
    }

    fn only_the_owner(account: AccountNumber) -> ! {
        abort_message(&format!("only the owner of {} changes its owner", account))
    }

    fn not_on_offer_to(account: AccountNumber, to: AccountNumber) -> ! {
        abort_message(&format!(
            "the ownership of {} is not on offer to {}",
            account, to
        ))
    }

    #[action]
    fn offerOwner(account: AccountNumber, to: AccountNumber) {
        if AccountTable::read().get_index_pk().get(&account).is_none() {
            does_not_exist(account);
        }
        let holder = owner_or_self(account);
        if get_sender() != holder {
            only_the_owner(account);
        }
        if AccountTable::read().get_index_pk().get(&to).is_none() {
            does_not_exist(to);
        }
        if to == holder {
            abort_message(&format!("{} is the owner of {} already", to, account));
        }
        let giver_sequence = AccountTable::read()
            .get_index_pk()
            .get(&holder)
            .unwrap()
            .authSequence;
        OwnerOfferTable::read_write()
            .put(&OwnerOffer {
                account,
                to,
                giver: holder,
                giverSequence: giver_sequence,
            })
            .unwrap();
        tell(OWNER_OFFERED, [account, holder, to]);
    }

    #[action]
    fn acceptOwner(account: AccountNumber) {
        let offers = OwnerOfferTable::read_write();
        let Some(offer) = offers.get_index_pk().get(&account) else {
            not_on_offer_to(account, get_sender())
        };
        if offer.to != get_sender() {
            not_on_offer_to(account, get_sender());
        }
        let owners = OwnershipTable::read_write();
        let previous = owner_or_self(account);
        // An ownership does not move while the account, or whoever gave
        // the offer, is frozen: nobody could take the offer back, and the
        // account's manager would come back under an owner that was not
        // there.
        for name in [account, offer.giver] {
            if FrozenTable::read().get_index_pk().get(&name).is_some() {
                abort_message(&format!("account {} is frozen", name));
            }
        }
        // The offer is its giver's of the day it was made.
        let giver_sequence = AccountTable::read()
            .get_index_pk()
            .get(&offer.giver)
            .map(|row| row.authSequence);
        if offer.giver != previous || giver_sequence != Some(offer.giverSequence) {
            abort_message(&format!(
                "the offer of the ownership of {} is void: the authorization of {} changed after it was made",
                account, offer.giver
            ));
        }
        if offer.to == account {
            // Given back to the account: it has no owner
            if let Some(row) = owners.get_index_pk().get(&account) {
                owners.remove(&row);
            }
        } else {
            owners
                .put(&Ownership {
                    account,
                    holder: offer.to,
                })
                .unwrap();
        }
        offers.remove(&offer);
        tell(OWNER_SET, [account, previous, offer.to]);
    }

    #[action]
    fn declineOwner(account: AccountNumber) {
        let offers = OwnerOfferTable::read_write();
        let Some(offer) = offers.get_index_pk().get(&account) else {
            not_on_offer_to(account, get_sender())
        };
        if offer.to != get_sender() {
            not_on_offer_to(account, get_sender());
        }
        offers.remove(&offer);
    }

    #[action]
    fn withdrawOffer(account: AccountNumber) {
        if get_sender() != owner_or_self(account) {
            only_the_owner(account);
        }
        let offers = OwnerOfferTable::read_write();
        let Some(offer) = offers.get_index_pk().get(&account) else {
            abort_message(&format!("the ownership of {} is not on offer", account))
        };
        offers.remove(&offer);
    }

    #[action]
    fn setManagerOf(account: AccountNumber, authService: AccountNumber) {
        let holds = OwnershipTable::read()
            .get_index_pk()
            .get(&account)
            .is_some_and(|row| row.holder == get_sender());
        if !holds {
            abort_message(&format!(
                "only the owner of {} replaces its manager",
                account
            ));
        }
        if FrozenTable::read().get_index_pk().get(&account).is_some() {
            abort_message(&format!("account {} is frozen", account));
        }
        assign_auth(account, authService);
    }

    #[action]
    fn getOwner(account: AccountNumber) -> Option<AccountNumber> {
        OwnershipTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.holder)
    }

    #[action]
    fn getOwnerOffer(account: AccountNumber) -> Option<AccountNumber> {
        OwnerOfferTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.to)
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
        if let Some(mut row) = account_table.get_index_pk().get(&name) {
            if row.authService == get_sender() {
                row.authSequence += 1;
                account_table.put(&row).unwrap();
            }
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
                assign_auth(account, AUTH_NONE);
                Wrapper::emit().history().froze(account, memo.clone());
            }
        }
    }

    #[action]
    fn unfreeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        check(get_sender() == SERVICE, "unauthorized");
        let frozen = FrozenTable::read_write();
        for account in accounts {
            if let Some(saved) = frozen.get_index_pk().get(&account) {
                assign_auth(account, saved.authService);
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
