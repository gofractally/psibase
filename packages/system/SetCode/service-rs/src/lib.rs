//! The `setcode` service: the code of accounts, its reference counts, the
//! staged code and the flags of services. The Rust form of
//! `../../src/SetCode.cpp`: the same tables, rows, order of checks and
//! texts, and two things more until that build has moved: an account can
//! hold stored code without running it (`holdCode`, `releaseCode`;
//! doc/consensus/claims-build.md, 3.3), and an account has further code
//! entries beside its code row, the folder of its pages first (`setEntry`,
//! `authEntry`; gofractally/psibase#3374). Privileged: it writes the
//! native code tables. And two things more of gofractally/psibase#3612:
//! an account takes code that is stored by its hash (`setCodeByHash`), and
//! every change of the code an account runs is told to `accounts`
//! (`codeChanged`), which moves the account's `authSequence`. And one
//! rule more: the code of a sub-account is set only by its primary
//! account, which sends or consents (`sent_by_primary_of`); the C++ form
//! still takes a sub-account's own send and its own consent.
//!
//! THE BUILT MODULE HOLDS ONE LINE NUMBER OF THIS FILE: where `setEntry`
//! inserts into the list of entries, an insert that can panic, and the
//! compiler keeps where. A line added or taken away above that place
//! changes one byte of the module, also where the change is a comment. So
//! a change of this file that moves its lines rides a commit that builds
//! the stored module again (`tools/check-stored-modules.py --store`; it
//! says whether the stored file is what the tree builds).

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "CodeRefCountTable", index = 0)]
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
    pub struct CodeRefCountRow {
        pub codeHash: Checksum256,
        pub vmType: u8,
        pub vmVersion: u8,
        // What the code inflates to, as it was stated (and checked by the
        // node) when its row was stored
        pub inflatedSize: u32,
        // The number of code rows and staged-code rows that name this code
        pub numRefs: u32,
    }
    impl CodeRefCountRow {
        #[primary_key]
        fn pk(&self) -> (Checksum256, u8, u8) {
            (self.codeHash, self.vmType, self.vmVersion)
        }
    }

    #[table(name = "StagedCodeTable", index = 1)]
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
    pub struct StagedCodeRow {
        pub from: AccountNumber,
        pub service: AccountNumber,
        pub id: u64,
        pub codeHash: Checksum256,
        pub vmType: u8,
        pub vmVersion: u8,
    }
    impl StagedCodeRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64, AccountNumber) {
            (self.from, self.id, self.service)
        }
    }

    #[table(name = "VerifySequenceTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct VerifySequenceRow {
        pub seq: u64,
    }
    impl VerifySequenceRow {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "DefaultVmVersionTable", index = 3)]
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
    pub struct DefaultVmVersionRow {
        pub vmVersion: u8,
    }
    impl DefaultVmVersionRow {
        #[primary_key]
        fn pk(&self) {}
    }

    // Code an account holds without running it (`holdCode`): it counts as
    // one more holder of the code, so the code stays stored while the row
    // is there. A service that stores a key with the id of its checker's
    // code holds that code (doc/consensus/claims-build.md, 3.3).
    #[table(name = "CodeHoldTable", index = 4)]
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
    pub struct CodeHoldRow {
        pub holder: AccountNumber,
        pub codeHash: Checksum256,
        pub vmType: u8,
        pub vmVersion: u8,
    }
    impl CodeHoldRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, Checksum256, u8, u8) {
            (self.holder, self.codeHash, self.vmType, self.vmVersion)
        }
    }
}

/// The UI event of a change of code (C++ `SystemService::CodeChanged`)
#[allow(non_snake_case)]
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub struct CodeChanged {
    pub service: psibase::AccountNumber,
    pub codeHash: psibase::Checksum256,
    pub vmType: u8,
    pub vmVersion: u8,
}

/// The merkle event of a change of code (C++ `SystemService::CodeSet`)
#[allow(non_snake_case)]
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct CodeSet {
    pub account: psibase::AccountNumber,
    pub codeHash: psibase::Checksum256,
    pub vmType: u8,
    pub vmVersion: u8,
}

/// The UI event of a change of an account's code entries
/// (gofractally/psibase#3374): the entry of the kind `kind` is `hash` from
/// here on. All zeros: the account has no entry of that kind any more.
/// Public, as `CodeChanged` is: it says what the row says to whoever reads
/// it. One for each write that changes the row; none for one that does not.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct EntryChanged {
    pub account: psibase::AccountNumber,
    pub kind: u8,
    pub hash: psibase::Checksum256,
}

/// THE MERKLE EVENT OF A CHANGE OF AN ACCOUNT'S CODE ENTRIES: its value,
/// packed (41 bytes: the account, least significant byte first, the kind,
/// the hash). Emitted through the `merkle` service by every `setEntry`
/// that changes the account's row, as `CodeSet` is for the code row, so
/// whoever holds its proof holds a receipt of the write.
///
/// The leaf is (emitter `setcode`, key, value): the key is the account, 8
/// bytes, least significant first, and then the kind, 1 byte
/// (`entry_set_key`), so the latest event of one kind of an account is
/// asked of `merkle+1` by that key, and no key of a `CodeSet` (8 bytes) is
/// one of these. `hash` all zeros: the entry was removed.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
#[psio(definition_will_not_change)]
pub struct EntrySet {
    pub account: psibase::AccountNumber,
    pub kind: u8,
    pub hash: psibase::Checksum256,
}

/// The key of the merkle event `EntrySet` of one kind of an account.
pub fn entry_set_key(account: psibase::AccountNumber, kind: u8) -> Vec<u8> {
    let mut key = account.value.to_le_bytes().to_vec();
    key.push(kind);
    key
}

/// The event bit of `CodeChanged` among the service's UI events, and of
/// `EntryChanged`.
pub const CODE_CHANGED_EVENT_BIT: u64 = 1;
pub const ENTRY_CHANGED_EVENT_BIT: u64 = 2;

/// The row of `transact` that names the chain's event indexer
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub struct EventIndexer {
    pub service: psibase::AccountNumber,
}

#[allow(non_snake_case)]
#[psibase::service(name = "setcode", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{
        entry_set_key, CodeChanged, CodeSet, EntryChanged, EntrySet, EventIndexer,
        CODE_CHANGED_EVENT_BIT, ENTRY_CHANGED_EVENT_BIT,
    };
    use psibase::services::{events, merkle};
    use psibase::*;

    const NO_CODE: Checksum256 = Checksum256([0u8; 32]);
    // The stated size of code (doc/consensus/claims.md, section 5)
    const REMOVAL_STATES_NO_SIZE: &str = "removing code states no size";
    const STORED_WITH_ANOTHER_SIZE: &str = "the code is stored with another size than was stated";
    // Code that is held (`holdCode`, `releaseCode`)
    const NOT_STORED: &str = "the code to hold is not stored";
    const NO_HOLD: &str = "the sender does not hold that code";
    // An account's further code entries (`setEntry`, `authEntry`)
    const ENTRY_KIND_ZERO: &str = "kind 0 is the account's own program, which is set with setCode";
    const ENTRY_NO_ACCOUNT: &str =
        "an account whose primary is 0 is no account: it has no code entries";
    const ENTRY_NOT_AUTHORISED: &str = "sender must match the account, or the account must have authorised this entry, with this kind and hash, (authEntry) in this transaction";
    const ENTRY_AUTH_BY: &str = "only the account itself, or the primary account of a sub-account, may authorise its code entries";
    // Code taken by its hash (`setCodeByHash`)
    const NO_HASH: &str = "empty code hash";
    const HASH_NOT_STORED: &str = "code is not stored";
    const NOT_A_PRIMARY: &str = "removeAllCode is sent by a primary account: a sub-account has no sub-accounts, and its own code is removed by its primary account";
    const NOT_THE_ACCOUNT: &str = "sender must match service account, or the account must have authorised this code, with this vmType and vmVersion, (authCode) in this transaction";
    const NOT_ITS_PRIMARY: &str = "the code of a sub-account is set by its primary account: it sends, or it has authorised exactly this code, with this vmType and vmVersion, (authCode) in this transaction";
    const CONSENT_BY_A_PRIMARY: &str =
        "only a primary account may authorise code: its own, or that of one of its sub-accounts";
    const CODE_SET_DAYS: u16 = 30;
    const TRANSACT: AccountNumber = account!("transact");
    const ACCOUNTS: AccountNumber = account!("accounts");
    // The place of EventIndexerTable among transact's tables
    const TRANSACT_EVENT_INDEXER_TABLE: u16 = 5;
    const EVENT_KIND_UI: u32 = 0;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn native(mode: KvMode) -> KvHandle {
        KvHandle::new(DbId::Native, &[], mode)
    }

    fn code_row(native: &KvHandle, service: AccountNumber) -> Option<CodeRow> {
        kv_get::<CodeRow, _>(native, &code_key(service)).unwrap()
    }

    fn new_code_row(service: AccountNumber) -> CodeRow {
        CodeRow {
            codeNum: service,
            flags: 0,
            codeHash: NO_CODE,
            vmType: 0,
            vmVersion: 0,
        }
    }

    // The row of code that is new: the node holds it to the size stated,
    // when it is written (one Brotli stream that inflates to exactly
    // `inflated_size`), and fails the transaction otherwise.
    fn put_code(
        native: &KvHandle,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
        inflated_size: u32,
        code: Vec<u8>,
    ) {
        kv_put(
            native,
            &code_by_hash_key(&code_hash, vm_type, vm_version),
            &CodeByHashRow {
                codeHash: code_hash,
                vmType: vm_type,
                vmVersion: vm_version,
                inflatedSize: inflated_size,
                code,
            },
        );
    }

    // Code that is already stored was stored with a size the node checked.
    // No row is written for it again, so the size stated now is held to
    // that one here.
    fn check_stated_size(
        refs: &CodeRefCountTable,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
        inflated_size: u32,
    ) {
        if let Some(count) = refs.get_index_pk().get(&(code_hash, vm_type, vm_version)) {
            check(
                count.inflatedSize == inflated_size,
                STORED_WITH_ANOTHER_SIZE,
            );
        }
    }

    // Whether the code was already there. `inflated_size`: what the code
    // is stored with, or what is stated for code that is new.
    fn increment_ref_count(
        refs: &CodeRefCountTable,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
        inflated_size: u32,
    ) -> bool {
        let mut count = refs
            .get_index_pk()
            .get(&(code_hash, vm_type, vm_version))
            .unwrap_or(CodeRefCountRow {
                codeHash: code_hash,
                vmType: vm_type,
                vmVersion: vm_version,
                inflatedSize: inflated_size,
                numRefs: 0,
            });
        check(
            count.inflatedSize == inflated_size,
            STORED_WITH_ANOTHER_SIZE,
        );
        count.numRefs = count.numRefs.wrapping_add(1);
        check(count.numRefs != 0, "Integer overflow");
        refs.put(&count).unwrap();
        count.numRefs > 1
    }

    fn decrement_ref_count(
        refs: &CodeRefCountTable,
        native: &KvHandle,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
    ) {
        let Some(mut count) = refs.get_index_pk().get(&(code_hash, vm_type, vm_version)) else {
            abort_message("Missing reference count")
        };
        count.numRefs = count.numRefs.wrapping_sub(1);
        if count.numRefs != 0 {
            refs.put(&count).unwrap();
        } else {
            refs.remove(&count);
            kv_remove(native, &code_by_hash_key(&code_hash, vm_type, vm_version));
        }
    }

    fn increment_verify_seq(flags: u64) {
        if flags & CodeRow::IS_VERIFY != 0 {
            let status = kv_get::<StatusRow, _>(&native(KvMode::Read), &status_key())
                .unwrap()
                .unwrap();
            if status
                .consensus
                .next
                .is_some_and(|next| next.blockNum != status.current.blockNum)
            {
                abort_message("Cannot update verify services while a consensus update is pending");
            }
            let table = VerifySequenceTable::read_write();
            let mut row = table.get_index_pk().get(&()).unwrap_or_default();
            row.seq += 1;
            table.put(&row).unwrap();
        }
    }

    // The version to record for a deployment. Version 0 in a request means
    // "whatever this chain's default is": every existing client sends 0.
    fn resolve_version(vm_type: u8, requested: u8) -> u8 {
        check(vm_type == 0, "unsupported type or version");
        if requested == 0 {
            return DefaultVmVersionTable::read_write()
                .get_index_pk()
                .get(&())
                .map_or(DEFAULT_VM_VERSION, |row| row.vmVersion);
        }
        check(
            requested <= VM_VERSION_TAIL_CALLS,
            "unsupported type or version",
        );
        requested
    }

    #[action]
    fn defaultVmVersion() -> u8 {
        resolve_version(0, 0)
    }

    #[action]
    fn setDefaultVmVersion(vmVersion: u8) {
        check(
            get_sender() == get_service(),
            "only setcode may set the default version",
        );
        check(
            vmVersion <= VM_VERSION_TAIL_CALLS,
            "unsupported type or version",
        );
        DefaultVmVersionTable::read_write()
            .put(&DefaultVmVersionRow { vmVersion })
            .unwrap();
    }

    #[action]
    fn init() {
        let refs = CodeRefCountTable::read_write();
        let native = native(KvMode::ReadWrite);
        let staged = StagedCodeTable::read_write();
        // clear ref counts table
        let rows: Vec<CodeRefCountRow> = refs.get_index_pk().iter().collect();
        for row in rows {
            refs.remove(&row);
        }
        // scan code table and increment ref counts
        let lower = psio::to_key(&(CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX));
        let mut upper = lower.clone();
        *upper.last_mut().unwrap() += 1;
        let mut from = lower;
        let mut flags = 0;
        loop {
            let found = kv_scan(&native, &from, &upper, flags, 64, 0);
            for key in &found.keys.0 {
                let row: CodeRow =
                    psio::from_pssz(&kv_get_bytes(&native, &key.0).unwrap()).unwrap();
                count_stored(&refs, &native, row.codeHash, row.vmType, row.vmVersion);
            }
            match found.keys.0.last() {
                Some(last) if found.more => {
                    from = last.0.clone();
                    flags = native_raw::SCAN_LOWER_EXCLUDED;
                }
                _ => break,
            }
        }
        // scan staged code
        for row in staged.get_index_pk().iter() {
            count_stored(&refs, &native, row.codeHash, row.vmType, row.vmVersion);
        }
        // and the code that is held (`holdCode`)
        for row in CodeHoldTable::read().get_index_pk().iter() {
            count_stored(&refs, &native, row.codeHash, row.vmType, row.vmVersion);
        }
    }

    // One more reference to code that is stored, for `init`: the size is
    // the one in the code's own row (0 where the hash names no stored
    // code: an account that has flags and no code).
    fn count_stored(
        refs: &CodeRefCountTable,
        native: &KvHandle,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
    ) {
        let size = stored_size(refs, native, code_hash, vm_type, vm_version).unwrap_or(0);
        increment_ref_count(refs, code_hash, vm_type, vm_version, size);
    }

    // The size code is stored with, if it is stored: from its count, or
    // (before `init` has counted it) from the head of the code's own row.
    // The size is read, not the code (`stored_code_size`).
    fn stored_size(
        refs: &CodeRefCountTable,
        native: &KvHandle,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
    ) -> Option<u32> {
        match refs.get_index_pk().get(&(code_hash, vm_type, vm_version)) {
            Some(count) => Some(count.inflatedSize),
            None => psibase::stored_code_size(native, &code_hash, vm_type, vm_version),
        }
    }

    fn code_changed(row: &CodeRow) {
        let data = psio::to_pssz(&CodeChanged {
            service: row.codeNum,
            codeHash: row.codeHash,
            vmType: row.vmType,
            vmVersion: row.vmVersion,
        });
        // (a public event: the record is the one a history event has)
        let packed = pack_history_event(None, CODE_CHANGED_EVENT_BIT, &data);
        unsafe { native_raw::emitEvent(EVENT_KIND_UI, packed.as_ptr(), packed.len() as u32) }
    }

    // WHETHER THE ACCOUNT `events` IS THE CHAIN'S EVENT SERVICE: it is the
    // event indexer `transact` has registered. One row read. The row is
    // `transact`'s, so the node opens it: this service is privileged.
    fn events_is_the_chains() -> bool {
        let base = KvHandle::open_direct(DbId::Service, &[], KvMode::Read);
        let key = psio::to_key(&(TRANSACT, TRANSACT_EVENT_INDEXER_TABLE, 0u8));
        kv_get_bytes(&base, &key)
            .and_then(|row| psio::from_pssz::<EventIndexer>(&row).ok())
            .is_some_and(|indexer| indexer.service == account!("events"))
    }

    // WHETHER A MERKLE EVENT CAN BE EMITTED NOW: `merkle` and `events` have
    // code, `events` is the chain's event service, and it holds the tree of
    // the block's merkle events (from its init or its first block on; not
    // yet in the transactions of a boot).
    fn merkle_events_open() -> bool {
        let native = native(KvMode::Read);
        let installed = |service: AccountNumber| {
            code_row(&native, service).is_some_and(|code| code.codeHash != NO_CODE)
        };
        installed(account!("merkle"))
            && installed(account!("events"))
            && events_is_the_chains()
            && events::Wrapper::call().merkleOpen()
    }

    // The merkle event of a change of code. Called after the code row AND
    // the code itself are written: the change may be of `merkle`'s or
    // `events`' own code, which the call below then runs. NOT for the code
    // of `merkle` and `events` themselves: the emit runs through both.
    fn prove_code(row: &CodeRow) {
        if row.codeNum == account!("merkle") || row.codeNum == account!("events") {
            return;
        }
        if !merkle_events_open() {
            return;
        }
        merkle::Wrapper::call().emit(
            0,
            row.codeNum.value.to_le_bytes().to_vec(),
            psio::to_pssz(&CodeSet {
                account: row.codeNum,
                codeHash: row.codeHash,
                vmType: row.vmType,
                vmVersion: row.vmVersion,
            }),
            CODE_SET_DAYS,
        );
    }

    // THE ACCOUNTS SERVICE IS TOLD THAT THE CODE AN ACCOUNT RUNS CHANGED
    // (`accounts::codeChanged`): once for each change of an account's code
    // row to other code, to its first code or to none, by whichever action
    // makes it, and never for a write that leaves the row as it was, for
    // staged code, for a hold, or for the removal of code from an account
    // that has none. It is told last, after the row and the code itself
    // are written and the proof is emitted: the change may be of the code
    // of `accounts`, which this call then runs. A failure there fails the
    // change whole. So does a change of code made WHILE AN ACTION OF
    // `accounts` RUNS (one that `accounts` calls out for, as it asks an
    // auth service, and that has an account's code set): `accounts` is not
    // entered a second time while it runs (`Cannot reenter service`), and
    // the call here is such an entry. Nothing of the change stays. A chain
    // that has no `accounts` (no code under that account) has nobody to
    // tell.
    fn tell_accounts(native: &KvHandle, service: AccountNumber) {
        if code_row(native, ACCOUNTS).is_some_and(|code| code.codeHash != NO_CODE) {
            psibase::services::accounts::Wrapper::call().codeChanged(service);
        }
    }

    // The consents given with authCode in this transaction that no setCode
    // has used yet. In memory only: a service's instance lives for one
    // transaction, and a transaction in which any call fails is undone
    // whole. A consent is for exactly the code that will run: the account,
    // the hash of the code (the compressed bytes, as `setCode` is given
    // them), and the VM type and version as recorded.
    static mut AUTHORIZED_CODE: Vec<(AccountNumber, Checksum256, u8, u8)> = Vec::new();

    #[allow(static_mut_refs)]
    fn authorized_code() -> &'static mut Vec<(AccountNumber, Checksum256, u8, u8)> {
        unsafe { &mut AUTHORIZED_CODE }
    }

    // Uses up the consent for exactly this code, if there is one.
    fn take_code_auth(
        service: AccountNumber,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
    ) -> bool {
        let wanted = (service, code_hash, vm_type, vm_version);
        match authorized_code().iter().position(|auth| *auth == wanted) {
            Some(at) => {
                authorized_code().remove(at);
                true
            }
            None => false,
        }
    }

    // SAFETY OF A SUB-ACCOUNT'S CODE: hosts run the code at some numbers of
    // an account unasked, and a primary account may name any signing
    // service for a sub-account. So a sub-account's own send and its own
    // consent give it no code: every road by which code is set asks this.
    fn sent_by_primary_of(account: AccountNumber) -> bool {
        get_sender() == code_sender(account)
    }

    fn check_sent_or_consented_by_primary(
        service: AccountNumber,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
    ) {
        let words = if service.is_subaccount() {
            NOT_ITS_PRIMARY
        } else {
            NOT_THE_ACCOUNT
        };
        check(
            sent_by_primary_of(service) || take_code_auth(service, code_hash, vm_type, vm_version),
            words,
        );
    }

    #[action]
    fn authCode(service: AccountNumber, codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        check(sent_by_primary_of(service), CONSENT_BY_A_PRIMARY);
        check(
            codeHash != NO_CODE,
            "authCode names the hash of the code to be set",
        );
        authorized_code().push((
            service,
            codeHash,
            vmType,
            resolve_version(vmType, vmVersion),
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn change_code(
        refs: &CodeRefCountTable,
        native: &KvHandle,
        service: AccountNumber,
        code_hash: Checksum256,
        vm_type: u8,
        vm_version: u8,
        inflated_size: u32,
        code: Vec<u8>,
    ) {
        let mut account = code_row(native, service).unwrap_or_else(|| new_code_row(service));

        if vm_type == account.vmType
            && vm_version == account.vmVersion
            && code_hash == account.codeHash
        {
            return;
        }

        // decrement old reference count
        if account.codeHash != NO_CODE {
            decrement_ref_count(
                refs,
                native,
                account.codeHash,
                account.vmType,
                account.vmVersion,
            );
        }

        increment_verify_seq(account.flags);

        let ran = account.codeHash;
        account.codeHash = code_hash;
        account.vmType = vm_type;
        account.vmVersion = vm_version;
        if account.codeHash != NO_CODE || account.flags != 0 {
            kv_put(native, &code_key(service), &account);
        } else {
            kv_remove(native, &code_key(service));
        }
        code_changed(&account);

        if !code.is_empty()
            && !increment_ref_count(refs, code_hash, vm_type, vm_version, inflated_size)
        {
            put_code(native, code_hash, vm_type, vm_version, inflated_size, code);
        }
        prove_code(&account);
        // (no code where there was none is no change of the code the
        // account runs, whatever version the request names)
        if ran != NO_CODE || code_hash != NO_CODE {
            tell_accounts(native, service);
        }
    }

    #[action]
    fn setCode(
        service: AccountNumber,
        vmType: u8,
        vmVersion: u8,
        inflatedSize: u32,
        code: Vec<u8>,
    ) {
        let refs = CodeRefCountTable::read_write();
        let native = native(KvMode::ReadWrite);
        let code_hash = if code.is_empty() {
            NO_CODE
        } else {
            sha256(&code)
        };
        let vm_version = resolve_version(vmType, vmVersion);
        // `code` is the module compressed, and `inflatedSize` what it
        // inflates to. No bytes remove the account's code, and state no
        // size. (The limit for a module is the node's to hold, when the
        // code's row is written: code that is stored is under it.)
        if code.is_empty() {
            check(inflatedSize == 0, REMOVAL_STATES_NO_SIZE);
        }
        check_sent_or_consented_by_primary(service, code_hash, vmType, vm_version);

        if !code.is_empty() {
            check_stated_size(&refs, code_hash, vmType, vm_version, inflatedSize);
        }
        change_code(
            &refs,
            &native,
            service,
            code_hash,
            vmType,
            vm_version,
            inflatedSize,
            code,
        );
    }

    // SAFETY OF THE OWNER'S FREEZE: one send that removes whatever code is
    // there under the sender's names, so a holder of the manager's key who
    // gives one more sub-account code does not make the owner's removal fail.
    #[action]
    fn removeAllCode() {
        let account = get_sender();
        check(!account.is_subaccount(), NOT_A_PRIMARY);
        let refs = CodeRefCountTable::read_write();
        let native = native(KvMode::ReadWrite);
        let vm_version = resolve_version(0, 0);
        for name in running_code_under(&native, account) {
            change_code(&refs, &native, name, NO_CODE, 0, vm_version, 0, Vec::new());
        }
    }

    #[action]
    fn stageCode(
        service: AccountNumber,
        id: u64,
        vmType: u8,
        vmVersion: u8,
        inflatedSize: u32,
        code: Vec<u8>,
    ) {
        let sender = get_sender();
        let refs = CodeRefCountTable::read_write();
        let staged = StagedCodeTable::read_write();

        check(!code.is_empty(), "Cannot stage empty code");
        let vm_version = resolve_version(vmType, vmVersion);
        let code_hash = sha256(&code);

        let row = StagedCodeRow {
            from: sender,
            service,
            id,
            codeHash: code_hash,
            vmType,
            vmVersion: vm_version,
        };
        check(
            staged.get_index_pk().get(&(sender, id, service)).is_none(),
            "staged code id must be unique",
        );

        if !increment_ref_count(&refs, code_hash, vmType, vm_version, inflatedSize) {
            put_code(
                &native(KvMode::ReadWrite),
                code_hash,
                vmType,
                vm_version,
                inflatedSize,
                code,
            );
        }
        staged.put(&row).unwrap();
    }

    #[action]
    fn unstageCode(service: AccountNumber, id: u64) {
        let sender = get_sender();
        let refs = CodeRefCountTable::read_write();
        let staged = StagedCodeTable::read_write();

        let Some(row) = staged.get_index_pk().get(&(sender, id, service)) else {
            abort_message("staged code does not exist")
        };

        decrement_ref_count(
            &refs,
            &native(KvMode::ReadWrite),
            row.codeHash,
            row.vmType,
            row.vmVersion,
        );
        staged.remove(&row);
    }

    #[action]
    fn setCodeStaged(
        from: AccountNumber,
        id: u64,
        vmType: u8,
        vmVersion: u8,
        codeHash: Checksum256,
    ) {
        let service = get_sender();
        let refs = CodeRefCountTable::read_write();
        let staged_table = StagedCodeTable::read_write();
        let native = native(KvMode::ReadWrite);

        check(vmType == 0, "unsupported type or version");

        // Verify and remove the staged code record
        let Some(staged) = staged_table.get_index_pk().get(&(from, id, service)) else {
            abort_message("staged code does not exist")
        };
        // The version was settled when the code was staged. 0 here accepts
        // it; anything else must name it.
        check(
            staged.codeHash == codeHash
                && staged.vmType == vmType
                && (vmVersion == 0 || staged.vmVersion == vmVersion),
            "staged code does not match",
        );
        let vm_version = staged.vmVersion;
        check_sent_or_consented_by_primary(service, codeHash, vmType, vm_version);
        staged_table.remove(&staged);

        let mut account = code_row(&native, service).unwrap_or_else(|| new_code_row(service));

        if vmType == account.vmType
            && vm_version == account.vmVersion
            && codeHash == account.codeHash
        {
            // The account runs this code already: the staged row's hold on
            // it goes with the staged row. The account's own hold remains,
            // so nothing is erased here (gofractally/psibase#3296).
            decrement_ref_count(&refs, &native, codeHash, vmType, vm_version);
            return;
        }

        // decrement old reference count
        if account.codeHash != NO_CODE {
            decrement_ref_count(
                &refs,
                &native,
                account.codeHash,
                account.vmType,
                account.vmVersion,
            );
        }

        increment_verify_seq(account.flags);

        account.codeHash = codeHash;
        account.vmType = vmType;
        account.vmVersion = vm_version;
        kv_put(&native, &code_key(service), &account);
        code_changed(&account);
        prove_code(&account);
        tell_accounts(&native, service);
    }

    // THE SENDER HOLDS CODE THAT IS STORED: one more holder of it, so the
    // code stays stored while the hold stands, whoever else lets go of it.
    // For a service that stores what only that code can check: a key, with
    // the id of its checker's code. `vmVersion` is the version the code is
    // stored under (no default is put in its place). A hold the sender has
    // already changes nothing.
    #[action]
    fn holdCode(codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        let holds = CodeHoldTable::read_write();
        let row = CodeHoldRow {
            holder: get_sender(),
            codeHash,
            vmType,
            vmVersion,
        };
        if holds
            .get_index_pk()
            .get(&(row.holder, codeHash, vmType, vmVersion))
            .is_some()
        {
            return;
        }
        // (the zero hash names no code, whatever is counted under it: the
        // rows of accounts that have flags and no code)
        if codeHash == Checksum256::default() {
            abort_message(NOT_STORED)
        }
        let refs = CodeRefCountTable::read_write();
        let Some(size) = stored_size(&refs, &native(KvMode::Read), codeHash, vmType, vmVersion)
        else {
            abort_message(NOT_STORED)
        };
        increment_ref_count(&refs, codeHash, vmType, vmVersion, size);
        holds.put(&row).unwrap();
    }

    // The sender lets go of code it holds. The code's row is removed where
    // it was the last holder, as for any holder.
    #[action]
    fn releaseCode(codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        let holds = CodeHoldTable::read_write();
        let Some(row) = holds
            .get_index_pk()
            .get(&(get_sender(), codeHash, vmType, vmVersion))
        else {
            abort_message(NO_HOLD)
        };
        decrement_ref_count(
            &CodeRefCountTable::read_write(),
            &native(KvMode::ReadWrite),
            codeHash,
            vmType,
            vmVersion,
        );
        holds.remove(&row);
    }

    // AN ACCOUNT'S FURTHER CODE ENTRIES (gofractally/psibase#3374): the row
    // of native table 34 beside its code row, one entry a kind, kinds
    // rising. The node holds every put of the row to its canonical form
    // (`CodeEntriesRow::canonical`) and gives no kind any meaning. This
    // service is the one that writes it, and it reads and writes through
    // that same check.

    // The consents given with authEntry in this transaction that no
    // setEntry has used yet, kept as authCode's are: in memory only, for
    // exactly the account, the kind and the hash.
    static mut AUTHORIZED_ENTRIES: Vec<(AccountNumber, u8, Checksum256)> = Vec::new();

    #[allow(static_mut_refs)]
    fn authorized_entries() -> &'static mut Vec<(AccountNumber, u8, Checksum256)> {
        unsafe { &mut AUTHORIZED_ENTRIES }
    }

    // Uses up the consent for exactly this write, if there is one.
    fn take_entry_auth(account: AccountNumber, kind: u8, hash: Checksum256) -> bool {
        let wanted = (account, kind, hash);
        match authorized_entries().iter().position(|auth| *auth == wanted) {
            Some(at) => {
                authorized_entries().remove(at);
                true
            }
            None => false,
        }
    }

    // The account's entries as the chain holds them: none where it has no
    // row. A row that is there is held to the canonical form HERE. No put
    // of a service and no state delta leaves another, but a row that came
    // with a snapshot is held by nothing, and this service builds on no
    // row that is not in the form: it refuses in the words of the rule
    // the row breaks, whatever the write asked for.
    fn entries_of(key: &[u8]) -> Vec<CodeEntry> {
        match kv_get_bytes(&native(KvMode::Read), key) {
            None => Vec::new(),
            Some(row) => match CodeEntriesRow::canonical(key, &row) {
                Ok(row) => row.entries,
                Err(why) => abort_message(&why.to_string()),
            },
        }
    }

    fn entry_changed(account: AccountNumber, kind: u8, hash: Checksum256) {
        let data = psio::to_pssz(&EntryChanged {
            account,
            kind,
            hash,
        });
        let packed = pack_history_event(None, ENTRY_CHANGED_EVENT_BIT, &data);
        unsafe { native_raw::emitEvent(EVENT_KIND_UI, packed.as_ptr(), packed.len() as u32) }
    }

    // The merkle event of a change of an account's entries (`EntrySet`),
    // where the chain takes merkle events now. No account is left out: an
    // entry changes nobody's code, `merkle`'s and `events`' included.
    fn prove_entry(account: AccountNumber, kind: u8, hash: Checksum256) {
        if !merkle_events_open() {
            return;
        }
        merkle::Wrapper::call().emit(
            0,
            entry_set_key(account, kind),
            psio::to_pssz(&EntrySet {
                account,
                kind,
                hash,
            }),
            CODE_SET_DAYS,
        );
    }

    #[action]
    fn authEntry(account: AccountNumber, kind: u8, hash: Checksum256) {
        // AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT, refused before
        // anything else is looked at: account 0, and the numbers 1 to 255,
        // whose primary is 0 by arithmetic. Account 0 is the sender of
        // what a node runs by itself, so neither "the sender is the
        // account" nor "the sender is the account's primary" may be asked
        // of one of them.
        check(account.base().value != 0, ENTRY_NO_ACCOUNT);
        let sender = get_sender();
        check(
            sender == account || (account.is_subaccount() && sender == account.base()),
            ENTRY_AUTH_BY,
        );
        check(kind != 0, ENTRY_KIND_ZERO);
        authorized_entries().push((account, kind, hash));
    }

    #[action]
    fn setEntry(account: AccountNumber, kind: u8, hash: Checksum256) {
        // (an account whose primary is 0: as in authEntry, before
        // anything else)
        check(account.base().value != 0, ENTRY_NO_ACCOUNT);
        check(kind != 0, ENTRY_KIND_ZERO);
        // The account itself, or anyone the account gave its consent to
        // for exactly this account, kind and hash (authEntry): the consent
        // is used up here, whether or not the write then changes the row.
        // The account's own write needs no consent and uses none up: one
        // it gave earlier stands until its transaction ends.
        if get_sender() != account {
            check(take_entry_auth(account, kind, hash), ENTRY_NOT_AUTHORISED);
        }
        let key = psio::to_key(&code_entries_key(account));
        let mut entries = entries_of(&key);
        let removing = hash == NO_CODE;
        match entries.binary_search_by_key(&kind, |entry| entry.kind) {
            // THE ROW IS AS THE WRITE WOULD LEAVE IT: nothing is written
            // (no put and no removal), and nothing is said.
            Ok(at) if entries[at].hash == hash => return,
            Err(_) if removing => return,
            Ok(at) if removing => {
                entries.remove(at);
            }
            Ok(at) => entries[at].hash = hash,
            Err(at) => entries.insert(at, CodeEntry { kind, hash }),
        }
        let native = native(KvMode::ReadWrite);
        if entries.is_empty() {
            // An account with no entry has no row.
            kv_remove_bytes(&native, &key);
        } else {
            let row = psio::to_pssz(&CodeEntriesRow { account, entries });
            // THE NODE'S CHECK AT THE PUT IS THE ONE THAT HOLDS THE FORM:
            // it is made of every put, whoever writes. This call of the
            // same function cannot fail while the arms above are right
            // (each leaves in the form a row that was in the form), and no
            // test reaches its refusal. It stays as the guard of those
            // arms: a fault made in them ends here, in the rule's words,
            // before this service asks the node for such a row.
            if let Err(why) = CodeEntriesRow::canonical(&key, &row) {
                abort_message(&why.to_string())
            }
            kv_put_bytes(&native, &key, &row);
        }
        entry_changed(account, kind, hash);
        prove_entry(account, kind, hash);
    }

    #[action]
    fn setFlags(service: AccountNumber, flags: u64) {
        check(get_sender() == get_service(), "incorrect sender");
        let native = native(KvMode::ReadWrite);
        let mut account = code_row(&native, service).unwrap_or_else(|| new_code_row(service));
        increment_verify_seq(account.flags ^ flags);

        account.flags = flags;
        if account.codeHash != NO_CODE || account.flags != 0 {
            kv_put(&native, &code_key(service), &account);
        } else {
            kv_remove(&native, &code_key(service));
        }
    }

    #[action]
    fn verifySeq() -> u64 {
        VerifySequenceTable::read()
            .get_index_pk()
            .get(&())
            .map_or(0, |row| row.seq)
    }

    // AN ACCOUNT TAKES CODE THAT IS STORED, NAMED BY ITS HASH: no bytes are
    // sent and no size is stated, the code is the one some account runs,
    // staged or holds. `vmType` and `vmVersion` are the ones the code is
    // stored under, exactly: no default is put in the version's place (as
    // `holdCode` names it; a chain whose default is 0 stores code under 0).
    // The sender is the account's primary account, or anyone that primary
    // gave its consent to for exactly this code (`authCode`); the consent
    // is used up here, whether or not the row then changes.
    //
    // The account is one more holder of the code, as after `setCode`, and
    // lets go of the code it ran. Its flags stay its own: nothing of
    // another account that runs the code comes with it. The tuple it runs
    // already changes nothing and is told to nobody.
    #[action]
    fn setCodeByHash(service: AccountNumber, codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        check(
            vmType == 0 && vmVersion <= VM_VERSION_TAIL_CALLS,
            "unsupported type or version",
        );
        check(codeHash != NO_CODE, NO_HASH);
        check_sent_or_consented_by_primary(service, codeHash, vmType, vmVersion);
        let refs = CodeRefCountTable::read_write();
        let native = native(KvMode::ReadWrite);
        let Some(size) = stored_size(&refs, &native, codeHash, vmType, vmVersion) else {
            abort_message(HASH_NOT_STORED)
        };

        let mut account = code_row(&native, service).unwrap_or_else(|| new_code_row(service));
        if vmType == account.vmType
            && vmVersion == account.vmVersion
            && codeHash == account.codeHash
        {
            return;
        }

        // The new code is counted before the old one is let go of.
        increment_ref_count(&refs, codeHash, vmType, vmVersion, size);
        if account.codeHash != NO_CODE {
            decrement_ref_count(
                &refs,
                &native,
                account.codeHash,
                account.vmType,
                account.vmVersion,
            );
        }

        increment_verify_seq(account.flags);

        account.codeHash = codeHash;
        account.vmType = vmType;
        account.vmVersion = vmVersion;
        kv_put(&native, &code_key(service), &account);
        code_changed(&account);
        prove_code(&account);
        tell_accounts(&native, service);
    }
}
