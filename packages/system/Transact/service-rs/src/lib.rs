//! The `transact` service: every transaction of the chain passes through
//! it. The Rust form of `../../src/Transact.cpp` (the query service,
//! RTransact.cpp, is not here): the same tables, rows, order of checks and
//! of calls, and texts.
//!
//! RELIED ON, as the C++ does: one instance of this service for a whole
//! transaction and a new one for the next. The statics below (the status
//! row read once, the transaction being run, the consents of runAs, the
//! work not completed) are that instance's.

#![allow(non_snake_case, static_mut_refs)]

mod auth;
mod state;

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

    #[table(name = "ResMonitoringConfigTable", index = 1)]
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
    pub struct ResMonitoringConfig {
        pub enabled: bool,
    }
    impl ResMonitoringConfig {
        #[primary_key]
        fn pk(&self) {}
    }

    // This table tracks block suffixes to verify TAPOS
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
        pub blockSuffixes: [u32; 256],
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
    use crate::auth::{authorized_by, check_run_as_auth, is_auth};
    use crate::state::*;
    use crate::tables::*;
    use crate::AuthTarget;
    use psibase::services::{events, virtual_server};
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
        let wasm_config = WasmConfigRow::default();
        kv_put(
            &native,
            &wasm_config_key(TRANSACTION_WASM_CONFIG_TABLE),
            &wasm_config,
        );
        kv_put(
            &native,
            &wasm_config_key(PROOF_WASM_CONFIG_TABLE),
            &wasm_config,
        );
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
            events::Wrapper::call_to(indexer.service).startBlock();
        }

        // Add head block to BlockSummaryTable; processTransaction uses it
        // to verify TAPoS on transactions.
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

        if res_monitoring_enabled() {
            virtual_server::Wrapper::call().notifyBlock(stat.current.blockNum);
        }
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
        EventIndexerTable::read_write()
            .put(&EventIndexer { service })
            .unwrap();
    }

    #[action]
    fn runAs(action: Action, allowedActions: Vec<ServiceMethod>) -> Vec<u8> {
        let _entered = enter();
        let requester = get_sender();
        let transact_status = TransactStatusTable::read().get_index_pk().get(&());
        crate::state::recurse();

        // The authority the action runs under (`authorizedAsOwner`). No
        // check of authority: the owner's.
        let mut by = ApprovedBy::Owner;
        // Which of `allowedActions` are consented to with the sender's
        // owner's authority: only those cover an owner-level action later.
        let mut allowed_by_owner = vec![true; allowedActions.len()];
        // (No status row: no check of authority.)
        if transact_status.is_some_and(|status| status.enforceAuth) {
            by = ApprovedBy::Other;
            allowed_by_owner = vec![false; allowedActions.len()];
            // WHO NEEDS NO FURTHER AUTHORITY to act as the sender: the
            // sender itself, the account it is a sub-account of, and the
            // sender's owner (its manager, where no owner is set).
            //
            // The sender's MANAGER, where an owner is set that is another
            // service, needs none for what is not owner-level
            // (gofractally/psibase#2593); an owner-level action, or one it
            // asks to be allowed (a pattern that covers one counts), is
            // the owner's to authorize, as it is for any other requester.
            let manager = accounts().getAuthOf(action.sender);
            let mut free = false;
            // What is checked, if not everything: `action` itself unless
            // `action_free`, and these of `allowedActions` (by their
            // places).
            let mut action_free = false;
            let mut checked_places: Option<Vec<usize>> = None;
            if requester == action.sender {
                // The sender itself. This runAs is the action the account
                // sent (a transaction's action, or the action of a runAs):
                // it runs its action under the authority it was let through
                // by. A runAs the account's CODE requests while another
                // action runs is nobody's authority: code is not the
                // account's owner.
                free = true;
                let mut running = running_authority();
                if running.sender == action.sender && running.service == get_service() {
                    // (What it consents to must be known now: the
                    // manager's approval is the owner's only where no
                    // owner is set.)
                    if running.by == ApprovedBy::Manager && !allowedActions.is_empty() {
                        running.by = if owner_row_of(action.sender).is_some() {
                            ApprovedBy::Other
                        } else {
                            ApprovedBy::Owner
                        };
                        set_running_authority(running);
                    }
                    by = running.by;
                }
                allowed_by_owner = vec![by == ApprovedBy::Owner; allowedActions.len()];
            } else if requester == action.sender.base() {
                free = true;
                by = ApprovedBy::Owner;
                allowed_by_owner = vec![true; allowedActions.len()];
            } else {
                let owner = owner_row_of(action.sender);
                if requester == owner.unwrap_or(manager) {
                    free = true;
                    by = ApprovedBy::Owner;
                    allowed_by_owner = vec![true; allowedActions.len()];
                } else if requester == manager {
                    action_free = !is_owner_level(manager, action.service, action.method);
                    let places: Vec<usize> = (0..allowedActions.len())
                        .filter(|place| {
                            let allowed = &allowedActions[*place];
                            is_owner_level(manager, allowed.service, allowed.method)
                        })
                        .collect();
                    free = action_free && places.is_empty();
                    checked_places = Some(places);
                }
            }
            if !free {
                let owner_level = is_owner_level(manager, action.service, action.method);
                // A consent in force covers the action: an owner-level
                // action only if the consent was given with the owner's
                // authority.
                let (matched, matched_by_owner) = if action_free {
                    (true, false)
                } else {
                    run_as_matches(
                        action.sender,
                        requester,
                        action.service,
                        action.method,
                        owner_level,
                    )
                };
                let checked: Vec<ServiceMethod> = match &checked_places {
                    Some(places) => places
                        .iter()
                        .map(|place| allowedActions[*place].clone())
                        .collect(),
                    None => allowedActions.clone(),
                };
                let (action_by_owner, checked_by_owner) = check_run_as_auth(
                    requester,
                    action.sender,
                    ServiceMethod {
                        service: action.service,
                        method: action.method,
                    },
                    &checked,
                    matched,
                );
                match &checked_places {
                    Some(places) => {
                        for (place, by_owner) in places.iter().zip(checked_by_owner) {
                            allowed_by_owner[*place] = by_owner;
                        }
                    }
                    None => allowed_by_owner = checked_by_owner,
                }
                if action_by_owner || matched_by_owner {
                    by = ApprovedBy::Owner;
                }
            }
        }

        for (allowed, by_owner) in allowedActions.iter().zip(&allowed_by_owner) {
            run_as_count(action.sender, action.service, allowed, 1, *by_owner);
        }
        let outer = running_authority();
        set_running_authority(RunningAuthority {
            sender: action.sender,
            service: action.service,
            by,
        });
        let result = call_action(&action);
        set_running_authority(outer);
        for (allowed, by_owner) in allowedActions.iter().zip(&allowed_by_owner) {
            run_as_count(action.sender, action.service, allowed, -1, *by_owner);
        }
        result
    }

    #[action]
    fn runAsAuthorized(action: Action, authorizers: Vec<AccountNumber>) -> Vec<u8> {
        let _entered = enter();
        check_privileged_sender();
        let transact_status = TransactStatusTable::read().get_index_pk().get(&());
        crate::state::recurse();

        // (No check of authority: the owner's.)
        let mut by = ApprovedBy::Owner;
        if transact_status.is_some_and(|status| status.enforceAuth) {
            let method = ServiceMethod {
                service: action.service,
                method: action.method,
            };
            match authorized_by(action.sender, method, &authorizers) {
                Some(true) => {}
                Some(false) => by = ApprovedBy::Other,
                None => abort_message(&format!(
                    "runAsAuthorized: the authorizers do not stand behind {} for {}::{}",
                    action.sender, action.service, action.method
                )),
            }
        }

        let outer = running_authority();
        set_running_authority(RunningAuthority {
            sender: action.sender,
            service: action.service,
            by,
        });
        let result = call_action(&action);
        set_running_authority(outer);
        result
    }

    #[action]
    fn isAuth(actions: Vec<AuthTarget>, authorizers: Vec<AccountNumber>) -> bool {
        let _entered = enter();
        is_auth(&actions, &authorizers)
    }

    #[action]
    fn checkFirstAuth(id: Checksum256, transaction: Transaction) -> bool {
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
            );
        }
        enforce_auth
    }

    #[action]
    fn execTrx(transaction: psio::pssz::Nested<Transaction>, speculative: bool) {
        let _entered = enter();
        check(!in_transaction(), "Cannot reenter execTrx");
        let sender = get_sender();
        check(
            sender.value == 0 || sender == account!("r-transact"),
            WRONG_SENDER,
        );
        crate::state::recurse();
        process_transaction(transaction.bytes(), speculative);
    }

    #[action]
    fn resMonitoring(enable: bool) {
        let _entered = enter();
        check(get_sender() == account!("vserver"), WRONG_SENDER);
        crate::state::recurse();
        ResMonitoringConfigTable::read_write()
            .put(&ResMonitoringConfig { enabled: enable })
            .unwrap();
        res_monitoring_set(enable);
    }

    #[action]
    fn isResMonitoring() -> bool {
        let _entered = enter();
        res_monitoring_enabled()
    }

    #[action]
    fn systemWrite(enable: bool) {
        let _entered = enter();
        check(get_sender() == account!("vserver"), WRONG_SENDER);
        if enable {
            begin_system_storage();
        } else {
            end_system_storage();
        }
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
    fn authorizedAsOwner(account: AccountNumber) -> bool {
        let _entered = enter();
        let mut running = running_authority();
        if running.sender != account || running.service != get_sender() {
            return false;
        }
        if running.by == ApprovedBy::Manager {
            // The manager approved, and nothing was read to know whether
            // the account has an owner besides: read now, once.
            running.by = if owner_row_of(account).is_some() {
                ApprovedBy::Other
            } else {
                ApprovedBy::Owner
            };
            set_running_authority(running);
        }
        running.by == ApprovedBy::Owner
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
    fn headTapos() -> (u8, u32) {
        let _entered = enter();
        head_tapos()
    }

    /// Emitted at the start of each block
    #[event(history, public)]
    fn blockStart(blockNum: BlockNum, blockTime: BlockTime) {}

    /// A transaction was applied: to the accounts its top-level actions
    /// were sent as, and nobody else
    #[event(history)]
    fn applied(who: Audience, id: Checksum256) {}

    /// Tells the accounts a transaction was applied as that it was
    pub fn announce_applied() {
        let (senders, id) = take_applied();
        if senders.is_empty() {
            return;
        }
        Wrapper::emit()
            .history()
            .applied(Audience::of(&senders), id);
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
    let packed = Vec::from_raw_parts(args, args_len as usize, args_len as usize);
    let Ok(args) = psio::from_pssz::<psibase::ProcessTransactionArgs>(&packed) else {
        psibase::abort_message("invalid arguments of processTransaction")
    };
    // The result of this call is the result of the transaction
    let results = state::process_transaction(args.transaction.bytes(), false);
    // Only here, where a block's transactions are applied: execTrx is a
    // trial run, which is in no block and may not emit.
    service::announce_applied();
    if !results.is_empty() {
        psibase::set_retval(&results);
    }
}
