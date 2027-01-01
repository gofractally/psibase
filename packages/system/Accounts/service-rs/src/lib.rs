//! The `accounts` service: the accounts of the chain, their auth services,
//! their transaction sequences, their owners, who decides for each, the
//! names a primary account gives its sub-accounts, and the number that ends
//! what was signed for an account before (`authSequence`). The C++ form is
//! `../../src/Accounts.cpp`; what it lacks of this one is listed at its top
//! (`TODO(cpp-catch-up)`).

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
        // A primary account's name as it was registered. A sub-account's
        // own name (its label), packed the same way; 0 while it has none.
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
        pub requests: u32,
        // AT MOST ONE: `changeOwner` is the only action that adds a
        // request, and it refuses while one is here. The row is read
        // each time an owner's entry is checked (`ownerAuth`), so how
        // long this is must stay a rule of this service and never be
        // for a sender to choose.
        pub pending: Vec<psibase::services::accounts::Request>,
    }
    impl OwnerRecord {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }
}

/// The UI events (`Accounts.hpp`, `AuthSeqMoved`).
#[allow(non_snake_case)]
pub mod ui {
    use psibase::services::accounts::Owner;
    use psibase::{AccountNumber, TimePointSec32};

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
        /// `OWNER_CREATED`, `OWNER_CLAIMED` or `OWNER_CHANGED`. Emitted
        /// once by the write of the owner, to the account alone; the
        /// history event `ownerChanged` records the same members.
        #[bit(4)]
        OwnerChanged {
            account: AccountNumber,
            ownerSequence: u64,
            owner: Option<Owner>,
            cause: u8,
        },
        /// A request was MADE for `account`, due at `due`. To the
        /// account alone, as the two below; the history events
        /// `requestMade`, `requestAccepted` and `requestEnded` record
        /// the same members.
        #[bit(5)]
        RequestMade {
            account: AccountNumber,
            id: u32,
            kind: u8,
            due: TimePointSec32,
        },
        /// The key the request names as the new owner ACCEPTED it.
        #[bit(6)]
        RequestAccepted { account: AccountNumber, id: u32 },
        /// The request is NO MORE. `how`: `REQUEST_SETTLED` or
        /// `REQUEST_CANCELLED`.
        #[bit(7)]
        RequestEnded {
            account: AccountNumber,
            id: u32,
            how: u8,
        },
        /// The owner of `account` FROZE it (`ownerFreeze`). To the
        /// account alone; the history event `ownerFroze` records the
        /// same member.
        #[bit(8)]
        OwnerFroze { account: AccountNumber },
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
        NewAccountMode, Owner, Ownership, Recovery, Request, ACTS_AS_PRIMARY, HELD, OWNER_CHANGED,
        OWNER_CLAIMED, OWNER_CREATED, OWNER_FROZEN, REQUEST_CANCELLED, REQUEST_OWNER_CHANGE,
        REQUEST_SETTLED,
    };
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::transact::ServiceMethod;
    use psibase::*;

    const MIN_ALLOWED_ACCOUNT_LENGTH: usize = 8;
    const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
    const TRANSACT: AccountNumber = account!("transact");
    const SETCODE: AccountNumber = account!("setcode");
    const ONLY_SETCODE: &str = "only setcode may report code changes";
    const SEQ_EXHAUSTED: &str = "auth sequence exhausted";
    const NOT_AN_AUTH_SERVICE: &str = "accounts cannot be an account's auth service";
    const UNKNOWN_AUTH_SERVICE: &str = "unknown auth service";
    // A sub-account and its label (`setSubName`, `getSub`)
    const EXPECTED_SUB: &str = "expected subaccount";
    const EXPECTED_PRIMARY: &str = "expected primary account";
    const ONLY_PRIMARY: &str = "only primary may manage subaccount";
    const UNKNOWN_PRIMARY: &str = "unknown primary account";
    const UNKNOWN_SUB: &str = "unknown subaccount";
    const BAD_LABEL: &str = "invalid subaccount label";
    const LABEL_TAKEN: &str = "subaccount label already exists";
    const BAD_LABEL_INDEX: &str = "invalid subaccount index";
    // A sub-account acts as its primary (`setActAs`)
    const STALE_AUTHORITY: &str = "stale subaccount authority";
    const NOT_AVAILABLE: &str = "delegation unavailable";
    const NOT_SUPPORTED: &str = "parent authority unsupported";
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

    fn is_frozen(account: AccountNumber, frozen: AccountNumber, so: &str) -> ! {
        if frozen == account {
            abort_message(&format!("{} is frozen by its owner: {}", account, so))
        }
        abort_message(&format!(
            "{} is a sub-account of {}, which is frozen by its owner: {}",
            account, frozen, so
        ))
    }

    fn state_of(account: AccountNumber) -> u8 {
        let row = AccountTable::read().get_index_pk().get(&account);
        row.map_or(0, |row| row.state)
    }

    fn not_while_held(account: AccountNumber) {
        if state_of(account) & HELD != 0 {
            is_held(account)
        }
    }

    // SAFETY OF THE OWNER'S FREEZE: the one reading of it. An account is
    // frozen with its primary account; a sub-account's own row never has
    // the bit (it takes no owner).
    fn frozen_by_owner_of(account: AccountNumber, state: u8) -> Option<AccountNumber> {
        let primary = account.base();
        let deciding = if account.is_subaccount() {
            state_of(primary)
        } else {
            state
        };
        (deciding & OWNER_FROZEN != 0).then_some(primary)
    }

    fn neither_held_nor_frozen(account: AccountNumber) {
        let state = state_of(account);
        if state & HELD != 0 {
            is_held(account)
        }
        if let Some(frozen) = frozen_by_owner_of(account, state) {
            is_frozen(account, frozen, "nothing can be done as it")
        }
    }

    fn decider_of(row: &Account) -> AccountNumber {
        if row.state & HELD != 0 || frozen_by_owner_of(row.accountNum, row.state).is_some() {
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

    // THE LABELS OF SUB-ACCOUNTS, table 4: one row for each sub-account
    // that has a label, and none for one that has not. After the table's
    // prefix the key is the primary account's number (8 bytes) and the
    // packed label (16 bytes), each most significant byte first; the
    // value is one byte, the sub-account's number (1 to 255). `setSubName`
    // alone writes it, and keeps it the mirror of the rows' `fullName`.
    fn open_label_index(mode: KvMode) -> KvHandle {
        let prefix = psio::to_key(&(SERVICE, 4u16, 0u8));
        KvHandle::new(DbId::Service, &prefix, mode)
    }

    fn label_key(primary: AccountNumber, label: u128) -> [u8; 24] {
        let mut key = [0u8; 24];
        key[..8].copy_from_slice(&primary.value.to_be_bytes());
        key[8..].copy_from_slice(&label.to_be_bytes());
        key
    }

    // A sub-account's own name as its row holds it: 0 for none, or a
    // label packed as a name is. Anything else is no row of this service's
    // writing, and nothing is built on it.
    fn label_of(row: &Account) -> u128 {
        let label = row.fullName;
        check(
            label == 0 || pack_account_name(&unpack_account_name(label)) == label,
            BAD_LABEL_INDEX,
        );
        label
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
                // A sub-account stands under its primary's record, here
                // too. The code table has a primary before its
                // sub-accounts, so that record is written by now if the
                // primary has code. A sub-account starts with no name of
                // its own.
                let own_name = if id.is_subaccount() {
                    check(
                        account_table.get_index_pk().get(&id.base()).is_some(),
                        UNKNOWN_PRIMARY,
                    );
                    0
                } else {
                    pack_account_name(&base)
                };
                reserve_name(&names, &name_key(&base, id.subaccount().0));
                account_table
                    .put(&Account {
                        accountNum: id,
                        authService: AUTH_DELEGATE,
                        authSequence: 0,
                        txSequence: 0,
                        fullName: own_name,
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
                abort_message(UNKNOWN_PRIMARY)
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

        // `str_name` is the name of the PRIMARY account: `name`'s own
        // where it is one, its primary's where it is a sub-account.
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

        // A SUB-ACCOUNT STANDS UNDER ITS PRIMARY'S RECORD, approved
        // beforehand or not: no record of the primary, no sub-account. The
        // name the number is held to is the primary's, in the primary's
        // row. A sub-account's own `fullName` is its label and is never
        // read as that name.
        if name.is_subaccount() {
            let Some(primary) = account_index.get(&name.base()) else {
                abort_message(UNKNOWN_PRIMARY)
            };
            check(primary.fullName == full_name, "account number collision");
        }

        let names = open_name_index();
        let key = name_key(&str_name, name.subaccount().0);
        if let Some(existing) = account_index.get(&name) {
            check(
                existing.accountNum == name
                    && (name.is_subaccount() || existing.fullName == full_name),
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
            UNKNOWN_AUTH_SERVICE,
        );
        reserve_name(&names, &key);

        account_table
            .put(&Account {
                accountNum: name,
                authService,
                authSequence: 0,
                txSequence: 0,
                // (a sub-account starts with no name of its own)
                fullName: if name.is_subaccount() { 0 } else { full_name },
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

    fn owner_of(account: AccountNumber) -> OwnerRecord {
        owner_record(account).unwrap_or_else(|| {
            abort_message(&format!(
                "{} has no owner: nothing is done as its owner",
                account
            ))
        })
    }

    fn first_owner(account: AccountNumber, owner: Owner, cause: u8) {
        if account.is_subaccount() {
            abort_message(&format!(
                "{} is a sub-account: it takes no owner; its parent's owner acts through the parent",
                account
            ));
        }
        let Owner::Key(key) = &owner;
        check(
            transaction_claims().contains(key),
            "the owner's key is not among the claims of the transaction: a key becomes an owner in a transaction it signs",
        );
        keep_checker_of(key);
        let record = OwnerRecord {
            account,
            ownerSequence: 1,
            owner,
            requests: 0,
            pending: Vec::new(),
        };
        OwnerTable::read_write().put(&record).unwrap();
        owner_changed(&record, cause);
    }

    fn keep_checker_of(key: &Claim) {
        let Some(code) = allowed_verifiers(&key.rawData)
            .iter()
            .filter_map(|verifier| checker_code(*verifier))
            .find(|code| code.codeHash == key.verifier)
        else {
            abort_message(NOT_A_CHECKER)
        };
        hold_checker_code(&code);
    }

    fn owner_changed(record: &OwnerRecord, cause: u8) {
        let (account, owner) = (record.account, Some(record.owner.clone()));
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

    fn transaction_claims() -> Vec<Claim> {
        psibase::services::transact::Wrapper::call()
            .getTransaction()
            .claims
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
        neither_held_nor_frozen(account);
        let record = owner_of(account);
        let Owner::Key(key) = &record.owner;
        if !claims.contains(key) {
            abort_message(&format!(
                "the transaction does not carry the claim of the owner's key of {}",
                account
            ));
        }
    }

    fn current_time() -> TimePointSec32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let row = kv_get_bytes(&native, &psio::to_key(&status_key())).unwrap();
        let status = psio::PsszView::<StatusRow>::trusted(&row);
        status.current().time().get()
    }

    fn later(time: TimePointSec32, by: u32) -> TimePointSec32 {
        match time.ticks().checked_add(by) {
            Some(ticks) => TimePointSec32::from_ticks(ticks),
            None => abort_message("a request's due time is past the last time a block can have"),
        }
    }

    fn request_of(account: AccountNumber, id: u32) -> (OwnerRecord, usize) {
        let found = owner_record(account).and_then(|record| {
            let at = record.pending.iter().position(|request| request.id == id)?;
            Some((record, at))
        });
        found.unwrap_or_else(|| abort_message(&format!("{} has no request {}", account, id)))
    }

    fn as_its_owner(action: &str) -> AccountNumber {
        let account = get_sender();
        if psibase_service::call_frame().owner != Some(account) {
            abort_message(&format!(
                "{} is done by the owner of {}: it is sent through transact::asOwner",
                action, account
            ));
        }
        account
    }

    fn request_ended(account: AccountNumber, id: u32, how: u8) {
        Wrapper::emit().history().requestEnded(account, id, how);
        crate::ui::AccountsUi::RequestEnded { account, id, how }.emit(&[account]);
    }

    #[action]
    fn changeOwner(newOwner: Owner) -> u32 {
        let account = as_its_owner("changeOwner");
        neither_held_nor_frozen(account);
        let mut record = owner_of(account);
        if let Some(pending) = record.pending.first() {
            abort_message(&format!(
                "{} has a change of owner pending (request {}): its owner cancels that one first",
                account, pending.id
            ));
        }
        let Owner::Key(key) = &newOwner;
        keep_checker_of(key);
        let accepted = transaction_claims().contains(key);

        let Some(id) = record.requests.checked_add(1) else {
            abort_message(&format!(
                "{} has had every request a request's number can count",
                account
            ))
        };
        record.requests = id;
        let kind = REQUEST_OWNER_CHANGE;
        let due = later(current_time(), Recovery::of(account).changeDelay);
        record.pending.push(Request {
            account,
            id,
            kind,
            newOwner,
            due,
            accepted,
            heldAt: None,
        });
        OwnerTable::read_write().put(&record).unwrap();
        Wrapper::emit()
            .history()
            .requestMade(account, id, kind, due);
        crate::ui::AccountsUi::RequestMade {
            account,
            id,
            kind,
            due,
        }
        .emit(&[account]);
        id
    }

    #[action]
    fn acceptOwner(target: AccountNumber, id: u32) {
        let frame = psibase_service::call_frame();
        check(
            frame.top || frame.owner.is_some(),
            "acceptOwner is an action of a transaction itself: no service accepts for a key",
        );
        let (mut record, at) = request_of(target, id);
        let request = &mut record.pending[at];
        let Owner::Key(key) = &request.newOwner;
        check(
            transaction_claims().contains(key),
            "the key that request names is not among the claims of the transaction: a key accepts in a transaction it signs",
        );
        if request.accepted {
            return;
        }
        request.accepted = true;
        OwnerTable::read_write().put(&record).unwrap();
        Wrapper::emit().history().requestAccepted(target, id);
        crate::ui::AccountsUi::RequestAccepted {
            account: target,
            id,
        }
        .emit(&[target]);
    }

    #[action]
    fn cancelRequest(id: u32) {
        let account = as_its_owner("cancelRequest");
        let (mut record, at) = request_of(account, id);
        record.pending.remove(at);
        OwnerTable::read_write().put(&record).unwrap();
        request_ended(account, id, REQUEST_CANCELLED);
    }

    // THE FREEZE IS NOT READ HERE. An account its owner froze has no
    // request: `ownerFreeze` ends each one, and `changeOwner` refuses a
    // frozen account. Nothing else keeps a request of a frozen account
    // from being put in force.
    #[action]
    fn settle(target: AccountNumber, id: u32) {
        let (mut record, at) = request_of(target, id);
        not_while_held(target);
        let request = record.pending.remove(at);
        if current_time().ticks() < request.due.ticks() {
            abort_message(&format!("request {} of {} is not due yet", id, target));
        }
        if !request.accepted {
            abort_message(&format!(
                "the key that request {} of {} names has not accepted it (acceptOwner)",
                id, target
            ));
        }
        record.owner = request.newOwner;
        record.ownerSequence += 1;
        OwnerTable::read_write().put(&record).unwrap();
        owner_changed(&record, OWNER_CHANGED);
        request_ended(target, id, REQUEST_SETTLED);
    }

    #[action]
    fn recoveryOf(account: AccountNumber) -> Recovery {
        Recovery {
            frozen: frozen_by_owner_of(account, state_of(account)).is_some(),
            ..Recovery::of(account)
        }
    }

    #[action]
    fn requestsOf(account: AccountNumber) -> Vec<Request> {
        owner_record(account).map_or(Vec::new(), |record| record.pending)
    }

    fn owner_with_requests(account: AccountNumber) -> Option<OwnerRecord> {
        owner_record(account).filter(|record| !record.pending.is_empty())
    }

    fn stop_requests(account: AccountNumber) {
        let Some(mut record) = owner_with_requests(account) else {
            return;
        };
        let now = current_time();
        for request in &mut record.pending {
            request.heldAt.get_or_insert(now);
        }
        OwnerTable::read_write().put(&record).unwrap();
    }

    fn resume_requests(account: AccountNumber) {
        let Some(mut record) = owner_with_requests(account) else {
            return;
        };
        let now = current_time();
        for request in &mut record.pending {
            if let Some(since) = request.heldAt.take() {
                let Some(held_for) = now.ticks().checked_sub(since.ticks()) else {
                    abort_message("a request's mark of a hold is after the time of this block")
                };
                request.due = later(request.due, held_for);
            }
        }
        OwnerTable::read_write().put(&record).unwrap();
    }

    fn runs_code(account: AccountNumber) -> bool {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let code = kv_get::<CodeRow, _>(&native, &code_key(account)).unwrap();
        code.is_some_and(|code| code.codeHash != Checksum256::default())
    }

    fn sub_account_that_runs_code(primary: AccountNumber) -> Option<AccountNumber> {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let mut from = psio::to_key(&code_key(primary.with_subaccount(Subaccount(1))));
        let past_the_last = prefix_end(&from[..from.len() - 1]);
        loop {
            let (reached, row) = kv_first(&native, &from, &past_the_last)?;
            let code: CodeRow = psio::from_pssz(&row).unwrap();
            if code.codeHash != Checksum256::default() {
                return Some(code.codeNum);
            }
            from = reached;
            from.push(0);
        }
    }

    #[action]
    fn ownerFreeze() {
        let account = as_its_owner("ownerFreeze");
        if runs_code(account) {
            abort_message(&format!(
                "{} runs code: remove it first (setcode::setCode with no code through transact::asOwner, ahead of ownerFreeze in the same transaction)",
                account
            ));
        }
        if let Some(sub) = sub_account_that_runs_code(account) {
            abort_message(&format!(
                "{}, a sub-account of {}, runs code: remove it first (setcode::setCode with no code, run as the sub-account by transact::runAs through transact::asOwner, ahead of ownerFreeze in the same transaction)",
                sub, account
            ));
        }
        let mut record = owner_of(account);
        let rows = AccountTable::read_write();
        let Some(mut row) = rows.get_index_pk().get(&account) else {
            does_not_exist(account)
        };
        row.state |= OWNER_FROZEN;
        rows.put(&row).unwrap();
        if !record.pending.is_empty() {
            for request in std::mem::take(&mut record.pending) {
                request_ended(account, request.id, REQUEST_CANCELLED);
            }
            OwnerTable::read_write().put(&record).unwrap();
        }
        Wrapper::emit().history().ownerFroze(account);
        crate::ui::AccountsUi::OwnerFroze { account }.emit(&[account]);
    }

    fn assign_auth(name: AccountNumber, auth_service: AccountNumber) {
        let account_table = AccountTable::read_write();
        let Some(mut account) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };

        check(auth_service != SERVICE, NOT_AN_AUTH_SERVICE);
        // AN AUTH SERVICE IS AN ACCOUNT THAT HAS A ROW, for an account that
        // takes another as for a new account (`create_account`). Code can
        // run as an account that has none (setcode asks for no row: a
        // primary may set code for a sub-account it never made), and it
        // would answer the question below. Such an account is refused
        // here, before it is asked anything.
        check(
            account_table.get_index_pk().get(&auth_service).is_some(),
            UNKNOWN_AUTH_SERVICE,
        );
        AuthWrapper::call_to(auth_service).canAuthUserSys(name);

        account.authService = auth_service;
        advance_auth_seq(&mut account);
        // (whoever let the account act as its primary did so for the auth
        // service it had: the bit goes with it, in the same write)
        account.state &= !ACTS_AS_PRIMARY;
        account_table.put(&account).unwrap();
        auth_seq_moved(name);
        end_acting_as(&account_table, name);
    }

    // THE ADDITION TO `authSequence`: by one, and checked. A number at its
    // end is not wrapped to 0, which would make every statement ever
    // signed for the account's first numbers good again: the action is
    // refused, and with it the whole change it was part of. (One other
    // place adds to a number, and leaves it at its end where this refuses:
    // `stop_acting`, by which a primary takes its name back.)
    fn advance_auth_seq(row: &mut Account) {
        let Some(next) = row.authSequence.checked_add(1) else {
            abort_message(SEQ_EXHAUSTED)
        };
        row.authSequence = next;
    }

    /// Says that the account's `authSequence` moved: at every write that
    /// moves it, and nowhere else.
    fn auth_seq_moved(account: AccountNumber) {
        crate::ui::AccountsUi::AuthSeqMoved { account }.emit(&[account]);
    }

    // THE BIT DOES NOT OUTLIVE THE PRIMARY THAT GAVE IT. A primary account
    // lets a sub-account act as it (`setActAs`) while it is the account it
    // is: with the auth service, the keys and the code it has. Wherever
    // the primary's OWN number moves (another auth service, `incAuthSeq`
    // by its auth service, other code, `signOut`), the primary is another
    // account than the one that said so, and every sub-account of it that
    // has bit 1 loses the bit here, in the same action, as `setActAs` with
    // `false` takes it (`stop_acting`): the bit and the sub-account's
    // number in one write, by one, and the sub-account is told. A
    // sub-account that has not the bit is read and not written. So whoever
    // comes to control the primary by another auth service, by other
    // code, or by new keys or a recovery FOR WHICH THE PRIMARY'S AUTH
    // SERVICE MOVES THE PRIMARY'S OWN NUMBER finds nobody acting as it by
    // an older word, and gives the bit again if it wants.
    //
    // WHAT THIS DOES NOT COVER: a change of the keys that speak for the
    // primary which leaves the primary's own number. This service knows an
    // account's auth service and nothing of whose keys that service goes
    // by, and nobody calls it for them: the owner of a primary under
    // `auth-delg` gets new keys or is recovered (the OWNER's number moves;
    // `auth-delg` moves the owned account's only at `setOwner`); a member
    // of a shared account that is itself an account gets new keys or is
    // recovered (the MEMBER's number moves; `auth-multi` moves the shared
    // account's only where its own record changes); the answer of a
    // definer of `auth-multi` changes (no number moves); the manager of a
    // primary under `auth-dyn` changes (`auth-dyn` moves no number); the
    // account that is the primary's auth service gets other code (that
    // account's number moves: `codeChanged`). After each of them every
    // bit the primary gave stands, and a sub-account goes on acting as
    // it. No rule is here for it; the primary's `signOut` ends every bit.
    // NOR DOES TAKING AN OWNER END A BIT (`claimOwner`, `newOwned`: the
    // owner's row is written, and no number moves). And nothing marks a
    // bit as given through the owner's entry: whoever controls the account
    // ends it, the owner by `signOut`, `setAuthServ` or `setActAs` with
    // `false` sent through the entry.
    //
    // Called after the primary's own row is written, by every write that
    // moves a number; a sub-account's own move ends nothing of its
    // siblings and is not looked at further.
    //
    // THE COST: the sub-accounts' rows lie behind their primary's in the
    // order of the keys (the low byte of the number, 1 to 255), so they
    // are read in one pass over that range, which touches no other
    // account: at most 256 reads (255 rows and the one that finds the
    // end; one read for a primary that has no sub-account), and at most
    // 255 rows written and 255 accounts told, one for each that had the
    // bit.
    fn end_acting_as(rows: &AccountTable, primary: AccountNumber) {
        if primary.is_subaccount() {
            return;
        }
        let first = primary.with_subaccount(Subaccount(1));
        let last = primary.with_subaccount(Subaccount(255));
        let acting: Vec<Account> = rows
            .get_index_pk()
            .range(first..=last)
            .filter(|row| row.state & ACTS_AS_PRIMARY != 0)
            .collect();
        for mut row in acting {
            let moved = stop_acting(&mut row);
            rows.put(&row).unwrap();
            if moved {
                auth_seq_moved(row.accountNum);
            }
        }
    }

    // THE BIT IS TAKEN BACK, WHATEVER THE SUB-ACCOUNT'S NUMBER IS: bit 1
    // of the row is cleared and the number moves by one, but for a number
    // at its end, which is left where it is. Answers whether the number
    // moved (the row is written either way, and the account is told only
    // of a number that moved).
    //
    // Everywhere else a number at its end refuses the action
    // (`advance_auth_seq`). Not here: this is done for the PRIMARY, at its
    // own move (`end_acting_as`) and at its `setActAs` with `false`, and A
    // PRIMARY IS NEVER LOCKED BY A SUB-ACCOUNT'S ROW. Refused, a primary
    // could not change its keys, its auth service or its code, nor sign
    // out, nor take the bit back, for as long as one sub-account that acts
    // as it had that number. Nothing is made good by leaving the number:
    // what was signed for the sub-account at its last number was signed
    // for it already, and whether its action is run as the primary is
    // read from the bit (`transact`), which is gone. What is NOT ENDED
    // there, as it is below the end: the sub-account's own sign-ins and
    // its own answers to staged transactions made at that number go on
    // (both rest on the number, both are the sub-account's and carry
    // nothing of the primary), and nothing tells its clients that the bit
    // went (the caller sends no `AuthSeqMoved` for a number that is left).
    fn stop_acting(row: &mut Account) -> bool {
        row.state &= !ACTS_AS_PRIMARY;
        match row.authSequence.checked_add(1) {
            Some(next) => {
                row.authSequence = next;
                true
            }
            None => false,
        }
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
                advance_auth_seq(&mut row);
                account_table.put(&row).unwrap();
                auth_seq_moved(name);
                end_acting_as(&account_table, name);
            }
        }
    }

    // SIGNING OUT EVERYWHERE: the sender's own number, by one. A sign-in's
    // token is held to the number, so every sign-in of the account made
    // before this ends, and so does what a primary account's sub-accounts
    // did as it (`end_acting_as`). No argument: nobody moves another
    // account's number by it.
    #[action]
    fn signOut() {
        let name = get_sender();
        let account_table = AccountTable::read_write();
        let Some(mut row) = account_table.get_index_pk().get(&name) else {
            does_not_exist(name)
        };
        advance_auth_seq(&mut row);
        account_table.put(&row).unwrap();
        auth_seq_moved(name);
        end_acting_as(&account_table, name);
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
                stop_requests(account);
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
                    resume_requests(account);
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
            neither_held_nor_frozen(sender);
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

    // A SUB-ACCOUNT'S OWN NAME. The primary account gives its sub-account
    // a label, changes it, or takes it away (the empty label). The label
    // is in the sub-account's row (`fullName`) and in the label index,
    // which finds the sub-account by it; no two sub-accounts of one
    // primary have the same label. The sub-account's number, its auth
    // service, its `authSequence` and its `state` are not touched, and
    // nothing is said: whatever was signed for the number stands.
    //
    // The checks, in order: the account is a sub-account; the sender is
    // its primary; both have a row; the label is a name or empty; the
    // label the row has now is the one the index holds for it.
    #[action]
    fn setSubName(child: AccountNumber, label: String) {
        check(
            child.is_subaccount() && child.base().value != 0,
            EXPECTED_SUB,
        );
        let primary = child.base();
        check(get_sender() == primary, ONLY_PRIMARY);
        let rows = AccountTable::read_write();
        check(rows.get_index_pk().get(&primary).is_some(), UNKNOWN_PRIMARY);
        let Some(mut row) = rows.get_index_pk().get(&child) else {
            abort_message(UNKNOWN_SUB)
        };
        let new = pack_account_name(&label);
        check(label.is_empty() || new != 0, BAD_LABEL);

        let labels = open_label_index(KvMode::ReadWrite);
        let number = [child.subaccount().0];
        let old = label_of(&row);
        if old != 0 {
            check(
                kv_get_bytes(&labels, &label_key(primary, old)).as_deref() == Some(&number[..]),
                BAD_LABEL_INDEX,
            );
        }
        // The label it has already: nothing is written.
        if new == old {
            return;
        }
        // The new label is taken first, and only if nobody has it; then
        // the old one is free for whoever asks next.
        if new != 0 {
            check(
                kv_put_new_bytes(&labels, &label_key(primary, new), &number),
                LABEL_TAKEN,
            );
        }
        if old != 0 {
            kv_remove_bytes(&labels, &label_key(primary, old));
        }
        row.fullName = new;
        rows.put(&row).unwrap();
    }

    // The sub-account of `parent` that has this label, or none: none where
    // the primary has no row, and none where the index has no entry. An
    // entry that names no such sub-account (a value that is not one
    // number from 1 to 255, no row, a row with another label) is damage,
    // and aborts.
    #[action]
    fn getSub(parent: AccountNumber, label: String) -> Option<AccountNumber> {
        check(
            !parent.is_subaccount() && parent.value != 0,
            EXPECTED_PRIMARY,
        );
        let packed = pack_account_name(&label);
        check(packed != 0, BAD_LABEL);
        let rows = AccountTable::read();
        rows.get_index_pk().get(&parent)?;
        let found = kv_get_bytes(&open_label_index(KvMode::Read), &label_key(parent, packed))?;
        check(found.len() == 1 && found[0] != 0, BAD_LABEL_INDEX);
        let child = parent.with_subaccount(Subaccount(found[0]));
        match rows.get_index_pk().get(&child) {
            Some(row) if row.fullName == packed => Some(child),
            _ => abort_message(BAD_LABEL_INDEX),
        }
    }

    // A SUB-ACCOUNT ACTS AS ITS PRIMARY, OR NO MORE: bit 1 of `state` of
    // the sub-account's row. While it is set, an action of a transaction
    // that the sub-account sends is run with the primary account as its
    // sender (`transact`): whoever decides for the sub-account then does
    // what the primary may do. Only the primary sets it, and clears it.
    //
    // The checks, in order: the account is a sub-account; the sender is
    // its primary; both have a row; and, TO SET IT, the sub-account's
    // auth service and its `authSequence` are the ones the primary names
    // (it says what it looked at: another auth service, or another
    // number, is another account than the one it means). Then, where the
    // bit is as asked already, nothing is written.
    //
    // TO SET IT, besides: neither account is held; and the sub-account's
    // auth service says that it takes this (`canActAsSys`: only its
    // `true` is a yes). An auth service that was not written for it has
    // no such action, and the call fails. That is meant: what such a
    // service lets through for the sub-account was signed for the
    // sub-account, not for the primary. (This service is not entered
    // while it asks, so neither row can change under the question.)
    //
    // TO CLEAR IT NEEDS NONE OF THAT, and the two the primary names are
    // not looked at: the primary takes its name back from a sub-account
    // that is held, from one whose auth service says nothing any more,
    // and from one whose number it cannot know. Who decides for a
    // sub-account moves its number when it likes (`incAuthSeq`), so a
    // number that had to be named would let a sub-account keep the bit
    // for as long as its number never stands still between the primary's
    // reading and its action. To take the bit back from whatever account
    // the sub-account is now is always what the primary means. SO AN OLD
    // WORD OF THE PRIMARY TO CLEAR THAT LAY UNSENT (an approved proposal
    // of a shared account, an accepted staged transaction) TAKES A BIT
    // THE PRIMARY GAVE AFTER IT, when it is run. That is meant, and held
    // as what is so (the case B25 of the vector file).
    //
    // The bit and the number move in one write, by one, and the
    // sub-account is told: what was signed for it before was signed for
    // the other account it then was. To clear the bit of a sub-account
    // whose number is at its end leaves the number (`stop_acting`); to
    // set it there is refused, as every other addition to a number is.
    //
    // The bit lasts while the primary is the account that gave it: a move
    // of the primary's own number takes it from every sub-account that
    // has it (`end_acting_as`).
    #[action]
    fn setActAs(
        child: AccountNumber,
        enabled: bool,
        expectedAuth: AccountNumber,
        expectedSeq: u64,
    ) {
        check(
            child.is_subaccount() && child.base().value != 0,
            EXPECTED_SUB,
        );
        let primary = child.base();
        check(get_sender() == primary, ONLY_PRIMARY);
        let rows = AccountTable::read_write();
        let Some(owner) = rows.get_index_pk().get(&primary) else {
            abort_message(UNKNOWN_PRIMARY)
        };
        let Some(mut row) = rows.get_index_pk().get(&child) else {
            abort_message(UNKNOWN_SUB)
        };
        check(
            !enabled || (row.authService == expectedAuth && row.authSequence == expectedSeq),
            STALE_AUTHORITY,
        );
        if (row.state & ACTS_AS_PRIMARY != 0) == enabled {
            return;
        }
        let moved = if enabled {
            check((owner.state | row.state) & HELD == 0, NOT_AVAILABLE);
            check(
                AuthWrapper::call_to(row.authService).canActAsSys(child, primary),
                NOT_SUPPORTED,
            );
            row.state |= ACTS_AS_PRIMARY;
            advance_auth_seq(&mut row);
            true
        } else {
            stop_acting(&mut row)
        };
        rows.put(&row).unwrap();
        if moved {
            auth_seq_moved(child);
        }
    }

    // THE CODE AN ACCOUNT RUNS CHANGED, says `setcode`, which alone
    // changes it: at each change of an account's code row to other code,
    // to its first code or to none, and at no write that leaves the row as
    // it was. The account is another program than the one statements were
    // signed for, so its number moves, by one, and it is told. The bit
    // that lets a sub-account act as its primary was given to the program
    // it was: it is cleared in the same write. Only this account's row,
    // and, where it is a primary account, the rows of its sub-accounts
    // that acted as it (`end_acting_as`): an account that names this one
    // as its auth service keeps its number, and its bit.
    //
    // An account with no row has no number: the services of a chain's
    // first block get their code, and code again, before `init` gives
    // them rows. Nothing is written for one.
    //
    // AN ACCOUNT ITS OWNER FROZE IS REFUSED, AND SO IS EACH OF ITS
    // SUB-ACCOUNTS, and `setcode` then undoes the change whole. This is
    // what keeps a frozen account and its sub-accounts without code:
    // `ownerFreeze` looks at the code once, and `setcode` keeps a consent
    // to code (`authCode`) for its whole transaction, which another
    // account uses up after the freeze. The refusal stands ahead of the
    // return for an account that has no row: code is set for a
    // sub-account that was never made.
    #[action]
    fn codeChanged(account: AccountNumber) {
        check(get_sender() == SETCODE, ONLY_SETCODE);
        let rows = AccountTable::read_write();
        let row = rows.get_index_pk().get(&account);
        let state = row.as_ref().map_or(0, |row| row.state);
        if let Some(frozen) = frozen_by_owner_of(account, state) {
            is_frozen(account, frozen, "the code it runs is not changed")
        }
        let Some(mut row) = row else {
            return;
        };
        advance_auth_seq(&mut row);
        row.state &= !ACTS_AS_PRIMARY;
        rows.put(&row).unwrap();
        auth_seq_moved(account);
        end_acting_as(&rows, account);
    }

    #[event(history)]
    fn froze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn unfroze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn ownerChanged(account: AccountNumber, ownerSequence: u64, owner: Option<Owner>, cause: u8) {}

    #[event(history)]
    fn requestMade(account: AccountNumber, id: u32, kind: u8, due: TimePointSec32) {}

    #[event(history)]
    fn requestAccepted(account: AccountNumber, id: u32) {}

    #[event(history)]
    fn requestEnded(account: AccountNumber, id: u32, how: u8) {}

    #[event(history)]
    fn ownerFroze(account: AccountNumber) {}
}
