//! The `transact` service: every transaction of the chain passes through
//! it. The Rust form of `../../src/Transact.cpp` (the query service,
//! RTransact.cpp, is not here): the same tables, rows, order of checks and
//! of calls, and texts, except what that file marks `TODO(cpp-catch-up)`.
//!
//! RELIED ON, as the C++ does: one instance of this service for a whole
//! transaction and a new one for the next. The statics below (the status
//! row read once, the transaction being run, the consents of runAs, the
//! work not completed) are that instance's.

#![allow(non_snake_case, static_mut_refs)]

mod auth;
#[cfg(target_family = "wasm")]
mod heap;
mod state;

/// WHAT `transact` CALLS ON THE EVENT INDEXER, the account its row names
/// (`regEvIdx`), whatever account that is. A service is the indexer by
/// having these three actions and being named in the row. The sender of
/// each call is `transact`. A call that fails fails what it is made in:
/// the second, the block's start.
#[psibase::service(
    name = "i-ev-index",
    actions = "EventIndexerActions",
    wrapper = "EventIndexerWrapper",
    structs = "event_indexer_action_structs",
    dispatch = false,
    pub_constant = false
)]
#[allow(non_snake_case, unused_variables)]
pub mod event_indexer {
    /// The account is, or is no longer, the indexer: called inside
    /// `regEvIdx`, with `true` on the account it names and with `false`
    /// on the one it replaces. So an indexer knows whether the roots it
    /// gives go into headers. A refusal fails the registration whole.
    /// The replaced account is not called where it has no code.
    #[action]
    fn indexerSet(indexer: bool) {
        unimplemented!()
    }

    /// A block starts: called once, in the node's own transaction at the
    /// block's start, before anything else of the block.
    #[action]
    fn startBlock() {
        unimplemented!()
    }

    /// The root of the block's proven events so far: called as the last
    /// thing of every transaction, the one at a block's start among them.
    /// The 32 bytes answered go into the block's header as they are.
    /// Nothing of the transaction runs after this call.
    #[action]
    fn saveMerkle() -> psibase::Checksum256 {
        unimplemented!()
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "TransactStatusTable", index = 0)]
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
    pub struct TransactStatus {
        pub enforceAuth: bool,
        pub bootTransactions: Option<Vec<Checksum256>>,
    }
    impl TransactStatus {
        #[primary_key]
        fn pk(&self) {}
    }

    // WHICH SERVICE BILLS (gofractally/psibase#3467). The one row names
    // the account of the service this one tells of every transaction (not
    // of a block's start: gofractally/psibase#3478), and which alone may
    // set the limits of a transaction it was started with
    // (`setTransactionLimits`). NO ROW IS NO BILLING: no call is made,
    // nothing is stored for it. The name of no billing service is written
    // in this service's code: only `setBillingService` writes the row, and
    // only this account sends it.
    #[table(name = "BillingServiceTable", index = 1)]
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
    pub struct BillingService {
        pub service: AccountNumber,
    }
    impl BillingService {
        #[primary_key]
        fn pk(&self) {}
    }

    // The number of the block startBlock last ran in: the header check
    // reads it to know that startBlock ran in this block, and its absence
    // that the chain is in its first block. (The block a transaction names
    // is not kept here: the node keeps the record of recent blocks.)
    #[table(name = "BlockSummaryTable", index = 2)]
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
    pub struct BlockSummary {
        pub blockNum: u32,
    }
    impl BlockSummary {
        #[primary_key]
        fn pk(&self) {}
    }

    // One row for each transaction that is not sequenced, from when it is
    // applied until a later transaction removes it after its expiration:
    // the expiration, in seconds, and the first 64 bits of its id.
    #[table(name = "AppliedTrxTable", index = 3)]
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
    #[psio(definition_will_not_change)]
    pub struct AppliedTrx {
        pub expiration: u32,
        pub id: u64,
    }
    impl AppliedTrx {
        #[primary_key]
        fn pk(&self) -> (u32, u64) {
            (self.expiration, self.id)
        }
    }

    #[table(name = "CallbacksTable", index = 4)]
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
    pub struct Callbacks {
        pub r#type: u32,
        pub actions: Vec<Action>,
    }
    impl Callbacks {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.r#type
        }
    }

    #[table(name = "EventIndexerTable", index = 5)]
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
    pub struct EventIndexer {
        pub service: AccountNumber,
    }
    impl EventIndexer {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "SnapshotInfoTable", index = 6)]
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
    pub struct SnapshotInfo {
        pub lastSnapshot: BlockTime,
        pub snapshotInterval: Seconds,
    }
    impl SnapshotInfo {
        #[primary_key]
        fn pk(&self) {}
    }

    // THE DEFAULT RUN LIMIT (gofractally/psibase#3471). The one row holds
    // the time, in nanoseconds, that this service gives the run of a
    // transaction whose authority it checks (`arm_run_limit`), until the
    // billing service sets another for it (its answer to
    // `startTransaction`, or `setTransactionLimits`). NO ROW IS THE
    // STARTING VALUE of
    // the code (`DEFAULT_RUN_LIMIT_NS`). Only `setRunLimit` writes the row,
    // and only this account sends it.
    #[table(name = "RunLimitTable", index = 7)]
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
    pub struct RunLimit {
        pub nanoseconds: u64,
    }
    impl RunLimit {
        #[primary_key]
        fn pk(&self) {}
    }

    // THE BYTES NOBODY WAS TOLD OF YET (gofractally/psibase#3478). A
    // block's start is a transaction of the node's own, and no billing
    // service is called in it. What it stored in the objective databases,
    // added and removed as the node counted them, is kept in this one row
    // until the next transaction that is ended with the billing service,
    // which hands it on with its own end (`endTransaction`, in the
    // system's bytes) and takes the row away. So a billing service's
    // measure of what the chain holds does not drift, and nothing is
    // called for it.
    //
    // THE SAME ROW KEEPS WHAT A TRANSACTION STORED AFTER THE LAST READING
    // ITS BILLING SERVICE WAS TOLD, which is the reading taken before its
    // end is called: what the end itself stored (a transaction has two
    // calls of its billing service, and none after the end), and what
    // the save of the event tree's root stored, which comes after
    // everything of the billing service has run (in a transaction that
    // emitted an event of the proven kind). Both are told with the next
    // end.
    //
    // THE ROW IS THERE ONLY WHILE A BILLING SERVICE IS NAMED AND ONLY
    // WHERE SOMETHING WAS STORED NET. A chain that names no billing
    // service writes none; a start, or the tail of a transaction, that
    // stored nothing net writes nothing; where the row is there, the
    // bytes join what it holds; and it goes when another service is named
    // or none is (`setBillingService`). Its own bytes are in what it
    // holds, from when it is made.
    #[table(name = "StartBytesTable", index = 8)]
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
    pub struct StartBytes {
        pub added: u64,
        pub removed: u64,
    }
    impl StartBytes {
        #[primary_key]
        fn pk(&self) {}
    }
}

/// An account whose authority is asked for, with the action it is asked
/// for, if any (C++ `SystemService::AuthTarget`)
#[derive(
    Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
)]
pub struct AuthTarget {
    pub sender: psibase::AccountNumber,
    pub action: Option<psibase::ServiceMethod>,
}

#[psibase::service(name = "transact", recursive = "true", tables = "tables")]
pub mod service {
    use crate::auth::{check_run_as_auth, is_auth};
    use crate::event_indexer::EventIndexerWrapper;
    use crate::state::*;
    use crate::tables::*;
    use crate::AuthTarget;
    use psibase::services::transact::{CallFrame, Gateway};
    use psibase::*;

    const WRONG_SENDER: &str = "Wrong sender";
    const CALLBACK_ON_TRANSACTION: u32 = 0;
    const CALLBACK_ON_BLOCK: u32 = 1;
    const CALLBACK_ON_FAILED_TRANSACTION: u32 = 2;
    const NOTIFY_ACCEPT_BLOCK: u32 = 0;
    const NOTIFY_ACCEPT_TRANSACTION: u32 = 1;
    const NOTIFY_REJECT_TRANSACTION: u32 = 2;

    /// This action enables the boot procedure to be split across multiple
    /// blocks. It is only called once, immediately after the boot
    /// transaction.
    #[action]
    fn startBoot(bootTransactions: Vec<Checksum256>) {
        let _entered = enter();
        crate::state::recurse();
        let table = TransactStatusTable::read_write();
        check(table.get_index_pk().get(&()).is_none(), "already started");
        table
            .put(&TransactStatus {
                enforceAuth: false,
                bootTransactions: Some(bootTransactions),
            })
            .unwrap();
    }

    #[action]
    fn finishBoot() {
        let _entered = enter();
        crate::state::recurse();
        let table = TransactStatusTable::read_write();
        match table.get_index_pk().get(&()) {
            None => check(
                status().head.is_none(),
                "fatal error: The boot process must use startBoot when split across multiple blocks",
            ),
            Some(status) => {
                check(!status.enforceAuth, "already started");
                let Some(boot) = &status.bootTransactions else { abort_message("Invariant failure") };
                check(boot.is_empty(), "Not all boot transactions have been run");
            }
        }
        table
            .put(&TransactStatus {
                enforceAuth: true,
                bootTransactions: None,
            })
            .unwrap();

        let native = native(KvMode::Write);
        kv_put(&native, &config_key(), &ConfigRow::default());
        // Each table's own default: the limits for proofs allow fewer
        // pages of memory than the limits for transactions.
        for table in [TRANSACTION_WASM_CONFIG_TABLE, PROOF_WASM_CONFIG_TABLE] {
            kv_put(
                &native,
                &wasm_config_key(table),
                &WasmConfigRow::default_for(table),
            );
        }
    }

    // CAUTION: startBlock() is critical to chain operations. If it fails,
    //          the chain stops.
    #[action]
    fn startBlock() {
        let _entered = enter();
        check(
            get_sender().value == 0,
            "Only native code may call startBlock",
        );
        crate::state::recurse();

        if let Some(indexer) = EventIndexerTable::read_write().get_index_pk().get(&()) {
            EventIndexerWrapper::call_to(indexer.service).startBlock();
        }

        // This block's number: processTransaction reads it to know that
        // startBlock ran.
        BlockSummaryTable::read_write()
            .put(block_summary())
            .unwrap();

        let stat = status();
        Wrapper::emit()
            .history()
            .blockStart(stat.current.blockNum, stat.current.time);

        let snap = SnapshotInfoTable::read_write();
        match snap.get_index_pk().get(&()) {
            Some(mut row) => {
                let interval = row.snapshotInterval.ticks();
                if interval != 0
                    && micros(stat.current.time).wrapping_sub(micros(row.lastSnapshot))
                        >= interval.wrapping_mul(1_000_000)
                {
                    kv_put(
                        &native(KvMode::Write),
                        &scheduled_snapshot_key(stat.current.blockNum),
                        &ScheduledSnapshotRow {
                            blockNum: stat.current.blockNum,
                        },
                    );
                    row.lastSnapshot = stat.current.time;
                    snap.put(&row).unwrap();
                }
            }
            None => {
                let Some(head) = &stat.head else {
                    abort_message("head does not exist yet")
                };
                snap.put(&SnapshotInfo {
                    lastSnapshot: head.header.time,
                    snapshotInterval: Seconds::from_ticks(0),
                })
                .unwrap();
            }
        }

        // NO BILLING SERVICE IS CALLED HERE (gofractally/psibase#3478): a
        // call that fails here gives the block up, and a billing service
        // is a network's own code. A billing service is handed the
        // block's number and time when a transaction is next started
        // with it; what this transaction stored is kept for it
        // (`keep_untold`, at the end of the transaction).
    }

    fn config_to_change() -> (KvHandle, ConfigRow) {
        let native = native(KvMode::ReadWrite);
        let config = kv_get::<ConfigRow, _>(&native, &config_key())
            .unwrap()
            .unwrap_or_default();
        (native, config)
    }

    #[action]
    fn setMaxBlockSize(bytes: u32) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let (native, mut config) = config_to_change();
        config.maxBlockSize = bytes;
        // The node checks the range when the row is written.
        kv_put(&native, &config_key(), &config);
    }

    #[action]
    fn setMaxUiEvents(count: u32) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let (native, mut config) = config_to_change();
        config.maxUiEvents = count;
        kv_put(&native, &config_key(), &config);
    }

    #[action]
    fn setMaxHistoryEvents(count: u32) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let (native, mut config) = config_to_change();
        // Every block and every transaction emits history events of the
        // system's own: below this, no transaction could raise it again.
        check(count >= 64, "a block must have room for 64 history events");
        config.maxHistoryEvents = count;
        kv_put(&native, &config_key(), &config);
    }

    #[action]
    fn setMaxCallDepth(depth: u32) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let (native, mut config) = config_to_change();
        if depth < ConfigRow::CALL_DEPTH_FLOOR {
            abort_message(&format!(
                "maxCallDepth must be at least {}",
                ConfigRow::CALL_DEPTH_FLOOR
            ));
        }
        if depth > ConfigRow::CALL_DEPTH_CEILING {
            abort_message(&format!(
                "maxCallDepth must be at most {}",
                ConfigRow::CALL_DEPTH_CEILING
            ));
        }
        config.maxCallDepth = Some(depth);
        kv_put(&native, &config_key(), &config);
    }

    // The least maxServicesPerTransaction may be while the objective
    // callbacks name `callback_services` distinct services: an objective
    // callback runs in every transaction, also in the one that sets the
    // limit again and in the one that removes the callback.
    fn services_needed(callback_services: usize) -> u32 {
        ConfigRow::SERVICES_PER_TRANSACTION_FLOOR + callback_services as u32
    }

    // The distinct services the objective callbacks name, with `added` if
    // it were one of them
    fn objective_callback_services(added: Option<&Action>) -> usize {
        let mut names: Vec<AccountNumber> = Vec::new();
        let mut add = |service: AccountNumber| {
            if !names.contains(&service) {
                names.push(service);
            }
        };
        if let Some(callbacks) = CallbacksTable::read_write()
            .get_index_pk()
            .get(&CALLBACK_ON_TRANSACTION)
        {
            for action in &callbacks.actions {
                add(action.service);
            }
        }
        if let Some(action) = added {
            add(action.service);
        }
        names.len()
    }

    #[action]
    fn setMaxServicesPerTransaction(count: u32) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let (native, mut config) = config_to_change();
        if count < ConfigRow::SERVICES_PER_TRANSACTION_FLOOR {
            abort_message(&format!(
                "maxServicesPerTransaction must be at least {}",
                ConfigRow::SERVICES_PER_TRANSACTION_FLOOR
            ));
        }
        if count > ConfigRow::SERVICES_PER_TRANSACTION_CEILING {
            abort_message(&format!(
                "maxServicesPerTransaction must be at most {}",
                ConfigRow::SERVICES_PER_TRANSACTION_CEILING
            ));
        }
        let callback_services = objective_callback_services(None);
        if count < services_needed(callback_services) {
            abort_message(&format!(
                "maxServicesPerTransaction must be at least {} while objective callbacks name {} services",
                services_needed(callback_services),
                callback_services
            ));
        }
        config.maxServicesPerTransaction = Some(count);
        kv_put(&native, &config_key(), &config);
    }

    #[action]
    fn setSnapTime(seconds: u32) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let stat = status();
        let table = SnapshotInfoTable::read_write();
        let interval = Seconds::from_ticks(seconds as i64);
        let row = match table.get_index_pk().get(&()) {
            None => SnapshotInfo {
                lastSnapshot: stat
                    .head
                    .as_ref()
                    .map_or(stat.current.time, |head| head.header.time),
                snapshotInterval: interval,
            },
            Some(mut row) => {
                row.snapshotInterval = interval;
                row
            }
        };
        table.put(&row).unwrap();
    }

    fn check_objective_callback(kind: u32) {
        match kind {
            CALLBACK_ON_BLOCK => abort_message("Objective block callbacks not supported"),
            CALLBACK_ON_TRANSACTION => {}
            CALLBACK_ON_FAILED_TRANSACTION => {
                abort_message("Objective failed transaction callbacks not supported")
            }
            _ => abort_message("Unknown callback type"),
        }
    }

    // (The kinds are stored in `native` under the node's numbers, which
    // are not these.)
    fn notify_type(kind: u32) -> u32 {
        match kind {
            CALLBACK_ON_BLOCK => NOTIFY_ACCEPT_BLOCK,
            CALLBACK_ON_TRANSACTION => NOTIFY_ACCEPT_TRANSACTION,
            CALLBACK_ON_FAILED_TRANSACTION => NOTIFY_REJECT_TRANSACTION,
            _ => abort_message("Unknown callback type"),
        }
    }

    #[action]
    fn addCallback(r#type: u32, objective: bool, action: Action) {
        let _entered = enter();
        let me = get_service();
        check(get_sender() == me, WRONG_SENDER);
        crate::state::recurse();
        if objective {
            check(
                action.sender == me,
                "Objective callbacks must have 'transact' as sender",
            );
            check_objective_callback(r#type);
            // The service it names is counted in every transaction from
            // now on (services_needed)
            let callback_services = objective_callback_services(Some(&action));
            let limit = kv_get::<ConfigRow, _>(&native(KvMode::Read), &config_key())
                .unwrap()
                .unwrap_or_default()
                .services_limit();
            if services_needed(callback_services) > limit {
                abort_message(&format!(
                    "objective callbacks naming {} services need maxServicesPerTransaction of at least {}",
                    callback_services,
                    services_needed(callback_services)
                ));
            }
            let table = CallbacksTable::read_write();
            let mut value = table.get_index_pk().get(&r#type).unwrap_or(Callbacks {
                r#type,
                actions: Vec::new(),
            });
            if !value.actions.contains(&action) {
                value.actions.push(action);
                table.put(&value).unwrap();
            }
        } else {
            check(
                action.sender.value == 0,
                "Subjective callbacks must not have a sender",
            );
            let native = native(KvMode::ReadWrite);
            let ntype = notify_type(r#type);
            let mut value = kv_get::<NotifyRow, _>(&native, &notify_key(ntype))
                .unwrap()
                .unwrap_or(NotifyRow {
                    type_: ntype,
                    actions: Vec::new(),
                });
            if !value.actions.contains(&action) {
                value.actions.push(action);
                kv_put(&native, &notify_key(ntype), &value);
            }
        }
    }

    #[action]
    fn removeCallback(r#type: u32, objective: bool, action: Action) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        if objective {
            let table = CallbacksTable::read_write();
            if let Some(mut value) = table.get_index_pk().get(&r#type) {
                if let Some(at) = value.actions.iter().position(|a| *a == action) {
                    value.actions.remove(at);
                    if value.actions.is_empty() {
                        table.remove(&value);
                    } else {
                        table.put(&value).unwrap();
                    }
                    return;
                }
            }
        } else {
            let native = native(KvMode::ReadWrite);
            let ntype = notify_type(r#type);
            if let Some(mut value) = kv_get::<NotifyRow, _>(&native, &notify_key(ntype)).unwrap() {
                if let Some(at) = value.actions.iter().position(|a| *a == action) {
                    value.actions.remove(at);
                    if value.actions.is_empty() {
                        kv_remove(&native, &notify_key(ntype));
                    } else {
                        kv_put(&native, &notify_key(ntype), &value);
                    }
                    return;
                }
            }
        }
        abort_message("Callback not found");
    }

    #[action]
    fn regEvIdx(service: AccountNumber) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        // REPLACING THE INDEXER. The account replaced is told it is no
        // longer the indexer and the account named is told it is, here,
        // so that neither takes events for a tree whose root reaches no
        // header. An account that has no code cannot be told and is
        // replaced untold: that is how a dead indexer is replaced. One
        // that has code and refuses stops the registration; its code is
        // removed first.
        let table = EventIndexerTable::read_write();
        let before = table.get_index_pk().get(&());
        table.put(&EventIndexer { service }).unwrap();
        if let Some(before) = before {
            if before.service != service && has_code(before.service) {
                EventIndexerWrapper::call_to(before.service).indexerSet(false);
            }
        }
        EventIndexerWrapper::call_to(service).indexerSet(true);
    }

    #[action]
    fn runAs(action: Action, allowedActions: Vec<ServiceMethod>) -> Vec<u8> {
        let _entered = enter();
        let requester = get_sender();
        let transact_status = TransactStatusTable::read().get_index_pk().get(&());
        crate::state::recurse();

        // (No status row: no check of authority.)
        if transact_status.is_some_and(|status| status.enforceAuth) {
            let decider = accounts().decider(action.sender);
            if requester != decider
                && requester != action.sender
                && (requester != action.sender.base() || decider == services::accounts::SERVICE)
            {
                let matched =
                    run_as_matches(action.sender, requester, action.service, action.method);
                check_run_as_auth(
                    requester,
                    action.sender,
                    ServiceMethod {
                        service: action.service,
                        method: action.method,
                    },
                    &allowedActions,
                    matched,
                );
            }
        }

        for allowed in &allowedActions {
            run_as_count(action.sender, action.service, allowed, 1);
        }
        let outer = set_frame(None);
        let result = call_action(&action);
        set_frame(outer);
        for allowed in &allowedActions {
            run_as_count(action.sender, action.service, allowed, -1);
        }
        result
    }

    #[action]
    fn asOwner(action: Action) -> Vec<u8> {
        let _entered = enter();
        check(
            take_owner_entry(),
            "asOwner is an action of a transaction itself: no service calls it",
        );
        crate::state::recurse();
        check(
            action.sender == get_sender(),
            "asOwner: the action is sent as the account that sends asOwner",
        );
        set_frame(Some(Frame {
            service: action.service,
            owner: Some(action.sender),
        }));
        call_action(&action)
    }

    #[action]
    fn callFrame() -> CallFrame {
        let _entered = enter();
        match frame() {
            Some(frame) if frame.service == get_sender() => CallFrame {
                top: frame.owner.is_none(),
                owner: frame.owner,
            },
            _ => CallFrame::default(),
        }
    }

    #[action]
    fn isAuth(actions: Vec<AuthTarget>, authorizers: Vec<AccountNumber>) -> bool {
        let _entered = enter();
        is_auth(&actions, &authorizers)
    }

    // `gateway`: what a node's gateway tells of the transaction, or none
    // (`psibase::services::transact::Gateway`). ANYBODY MAY ASK, with any
    // gateway: this is a question. It stores nothing and its answer lets
    // nothing through, so the sender is not looked at.
    #[action]
    fn checkFirstAuth(id: Checksum256, transaction: Transaction, gateway: Option<Gateway>) -> bool {
        let _entered = enter();
        check(
            !transaction.actions.is_empty(),
            "transaction has no actions",
        );
        crate::state::recurse();
        // (A sequenced transaction's sequence is not looked at here:
        // nothing is stored by this action.)
        let enforce_auth = check_tapos(&id, &transaction.tapos, true, false);
        if enforce_auth {
            check_auth(
                &transaction.actions[0],
                &transaction.claims,
                true,
                true,
                None,
                gateway.as_ref(),
            );
        }
        enforce_auth
    }

    // `gateway`: as for `checkFirstAuth`. Every sender of the transaction
    // is asked about with it, not the first alone.
    #[action]
    fn execTrx(
        transaction: psio::pssz::Nested<Transaction>,
        speculative: bool,
        gateway: Option<Gateway>,
    ) {
        let _entered = enter();
        check(!in_transaction(), "Cannot reenter execTrx");
        let sender = get_sender();
        check(
            sender.value == 0 || sender == account!("transact+1"),
            WRONG_SENDER,
        );
        crate::state::recurse();
        process_transaction(transaction.bytes(), speculative, gateway.as_ref());
    }

    // Names the service that bills, or none (see `BillingServiceTable`).
    // THE NULL ACCOUNT SAYS NONE, and is the one form of it: it takes the
    // row away, and no row is kept that names nobody. (A chain starts with
    // none; it needs no billing service.) Sent by this account alone:
    // whoever may act as `transact` decides who bills, and no service
    // turns itself on.
    //
    // THE FIRST CALL: a service that is named is called here, once, after
    // the row is written (`start_billing`), with the block it is started
    // in. None calls nobody, and the service that billed is not told. What
    // is set already is left as it is: nothing is written and nobody is
    // called.
    //
    // A TRANSACTION OF THIS ONE ACTION, SENT BY THIS ACCOUNT, MAKES NONE OF
    // A TRANSACTION'S CALLS TO A BILLING SERVICE (gofractally/psibase#3478;
    // `is_set_billing_service`): a billing service that aborts in its calls
    // cannot stop the transaction that takes it away.
    #[action]
    fn setBillingService(service: AccountNumber) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        crate::state::recurse();
        let service = (service.value != 0).then_some(service);
        if service == billing_service() {
            return;
        }
        // What the service that billed was not told yet goes with it: the
        // service that comes counts what the chain holds at its own
        // start, and none is told nothing.
        drop_untold();
        let table = BillingServiceTable::read_write();
        match service {
            Some(service) => {
                table.put(&BillingService { service }).unwrap();
                start_billing(service);
            }
            None => {
                table.erase(&());
                no_billing_service();
            }
        }
    }

    // The service that bills, or the null account where none is named.
    #[action]
    fn getBillingService() -> AccountNumber {
        let _entered = enter();
        billing_service().unwrap_or_default()
    }

    // Sets the default run limit, in nanoseconds (see `RunLimitTable`).
    // Sent by this account alone, as `setBillingService` is. A limit under
    // the least is refused: every transaction is given the default, the
    // one that sets it again too, and a chain whose default cuts every
    // transaction could not be given another.
    #[action]
    fn setRunLimit(nanoseconds: u64) {
        let _entered = enter();
        check(get_sender() == get_service(), WRONG_SENDER);
        check(nanoseconds >= LEAST_RUN_LIMIT_NS, RUN_LIMIT_UNDER_THE_LEAST);
        RunLimitTable::read_write()
            .put(&RunLimit { nanoseconds })
            .unwrap();
    }

    #[action]
    fn getRunLimit() -> u64 {
        let _entered = enter();
        run_limit()
    }

    // THE ONE CALL BACK OF A BILLING SERVICE: other limits for the
    // transaction being run, in the place of those it answered
    // `startTransaction` with. An absent `runNs` is the default run limit
    // again. Taken from the service the transaction was started with, and
    // from nobody else: not from a service `setBillingService` named in
    // this transaction, and from nobody in a transaction no billing
    // service was started in. Taken between the return of
    // `startTransaction` and the call of `endTransaction` only. No value
    // is refused; the answer is the limits in force after the call.
    #[action]
    fn setTransactionLimits(
        limits: psibase::services::billing::TransactionLimits,
    ) -> psibase::services::billing::TransactionLimits {
        let _entered = enter();
        check(started_with() == Some(get_sender()), WRONG_SENDER);
        set_transaction_limits(&limits)
    }

    #[action]
    fn setWork(work: bool) {
        let _entered = enter();
        set_work(get_sender(), work);
    }

    #[action]
    fn getTransaction() -> Transaction {
        let _entered = enter();
        match transaction_bytes() {
            Some(bytes) => psio::from_pssz(bytes).unwrap(),
            None => abort_message("No transaction"),
        }
    }

    #[action]
    fn isTransaction() -> bool {
        let _entered = enter();
        in_transaction()
    }

    #[action]
    fn currentBlock() -> BlockHeader {
        let _entered = enter();
        status().current.clone()
    }

    #[action]
    fn headBlock() -> BlockHeader {
        let _entered = enter();
        match &status().head {
            Some(head) => head.header.clone(),
            None => abort_message("head does not exist yet"),
        }
    }

    #[action]
    fn signingHead() -> SigningHead {
        let _entered = enter();
        signing_head()
    }

    /// Emitted at the start of each block
    #[event(history, public)]
    fn blockStart(blockNum: BlockNum, blockTime: BlockTime) {}

    /// A transaction was applied: to the accounts its top-level actions
    /// were sent as, and nobody else. An event names at most 64 accounts:
    /// a transaction with more distinct senders is announced with one
    /// event for each 64 of them, in action order, each with the same id,
    /// so every sender is in exactly one (gofractally/psibase#2720).
    #[event(history)]
    fn applied(who: Audience, id: Checksum256) {}

    /// Tells the accounts a transaction was applied as that it was.
    ///
    /// EVERY DISTINCT SENDER IS TOLD, ONCE (gofractally/psibase#2720): the
    /// distinct senders, in action order by first occurrence, 64 to an
    /// event (`MAX_UI_EVENT_AUDIENCE`), as many events as that takes. The
    /// C++ service does the same, line for line (Transact.cpp:
    /// announceApplied); the number of events is counted against the
    /// block's limit, so it is a rule of consensus.
    ///
    /// The senders are told apart by sorting, not by looking each one up
    /// in the list of those seen: a transaction may have as many senders
    /// as its size allows, and this stays n log n.
    pub fn announce_applied() {
        let (senders, id) = take_applied();
        if senders.is_empty() {
            return;
        }
        // (sender, place of the action): sorted, the first action of each
        // sender is the first of its entries
        let mut order: Vec<(u64, u32)> = Vec::with_capacity(senders.len());
        for (i, sender) in senders.iter().enumerate() {
            order.push((sender.value, i as u32));
        }
        drop(senders);
        order.sort_unstable();
        order.dedup_by_key(|entry| entry.0);
        // Back in action order
        order.sort_unstable_by_key(|entry| entry.1);
        for chunk in order.chunks(crate::state::MAX_UI_EVENT_AUDIENCE) {
            let readers: Vec<AccountNumber> = chunk
                .iter()
                .map(|entry| AccountNumber::new(entry.0))
                .collect();
            Wrapper::emit()
                .history()
                .applied(Audience::of(&readers), id);
        }
    }
}

/// The node's entry for a transaction of a block: its arguments are a
/// packed `ProcessTransactionArgs`, placed through `psibase_alloc`. NOT
/// through dispatch: no re-entry guard is set and the sender stays 0.
///
/// All transactions pass through this function, so it's critical for chain
/// operations.
///
/// # Safety
/// The node's call.
#[cfg(target_family = "wasm")]
#[no_mangle]
pub unsafe extern "C" fn processTransaction(args: *mut u8, args_len: u32) {
    use psibase::ProcessTransactionArgsPsszAccessors as _;
    let packed = Vec::from_raw_parts(args, args_len as usize, args_len as usize);
    let Ok(args) = psio::PsszView::<psibase::ProcessTransactionArgs>::new(&packed) else {
        psibase::abort_message("invalid arguments of processTransaction")
    };
    // The result of this call is the result of the transaction.
    // NO GATEWAY: a block's transaction is asked about as it always was,
    // on every node the same.
    let results = state::process_transaction(args.transaction().bytes(), false, None);
    // Only here, where a block's transactions are applied: execTrx is a
    // trial run, which is in no block and may not emit.
    service::announce_applied();
    if !results.is_empty() {
        psibase::set_retval(&results);
    }
}
