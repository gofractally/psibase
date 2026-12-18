//! The `auth-sig` service: the auth service for accounts controlled by
//! keys. The Rust form of `../../src/AuthSig.cpp` and of the state machine
//! in `../../include/services/system/AuthSig.hpp`: the same tables, rows,
//! order of checks and texts. What the service decides, and why, is
//! written there.

#[psibase::service_tables]
pub mod tables {
    use psibase::services::auth_sig::{AccountState, AuthKey, PendingChange, PriorOwnerKey};
    use psibase::*;

    pub const DEFAULT_PAUSE_SECONDS: u32 = 24 * 60 * 60;
    pub const DEFAULT_FREEZE_SECONDS: u32 = 7 * 24 * 60 * 60;

    #[table(name = "AuthTable", index = 0)]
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
    pub struct AuthRecord {
        pub account: AccountNumber,
        pub owner: AuthKey,
        pub active: AuthKey,
        pub partner: Option<AccountNumber>,
        pub pauseSeconds: u32,
        pub freezeSeconds: u32,
        pub state: AccountState,
        pub stateSince: Option<TimePointSec>,
        pub stateUntil: Option<TimePointSec>,
        pub pending: Option<PendingChange>,
        pub priorOwners: Vec<PriorOwnerKey>,
        pub nextRequestId: u32,
    }
    impl AuthRecord {
        pub fn new(
            account: AccountNumber,
            owner: AuthKey,
            active: AuthKey,
            partner: Option<AccountNumber>,
        ) -> Self {
            AuthRecord {
                account,
                owner,
                active,
                partner,
                pauseSeconds: DEFAULT_PAUSE_SECONDS,
                freezeSeconds: DEFAULT_FREEZE_SECONDS,
                state: AccountState::Normal,
                stateSince: None,
                stateUntil: None,
                pending: None,
                priorOwners: Vec::new(),
                nextRequestId: 1,
            }
        }

        fn partner_or_none(&self) -> AccountNumber {
            self.partner.unwrap_or_default()
        }

        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
        // By the active key's fingerprint
        #[computed_key]
        #[secondary_key(1)]
        fn by_active_key(&self) -> (Checksum256, AccountNumber) {
            (sha256(&self.active.key.0), self.account)
        }
        #[computed_key]
        #[secondary_key(2)]
        fn by_partner(&self) -> (AccountNumber, AccountNumber) {
            (self.partner_or_none(), self.account)
        }
        // The partner an account that is not in its normal state waits for
        #[computed_key]
        #[secondary_key(3)]
        fn by_waiting_partner(&self) -> (AccountNumber, AccountNumber) {
            let waiting = if self.state == AccountState::Normal {
                AccountNumber::default()
            } else {
                self.partner_or_none()
            };
            (waiting, self.account)
        }
    }

    #[table(name = "RecoveryTable", index = 1)]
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
    pub struct RecoveryRequest {
        pub account: AccountNumber,
        pub id: u32,
        pub owner: AuthKey,
        pub active: AuthKey,
        pub signedBy: AuthKey,
        pub time: TimePointSec,
    }
    impl RecoveryRequest {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.id)
        }
    }
}

/// The state machine of a record. These functions are the only code that
/// moves a record from one state to another.
pub mod machine {
    use crate::tables::AuthRecord;
    use psibase::services::auth_sig::{AccountState, ChangeKind, PriorOwnerKey};
    use psibase::TimePointSec;

    pub fn seconds(time: TimePointSec) -> i64 {
        time.since_epoch().ticks() as i64
    }

    pub fn plus(time: TimePointSec, by: i64) -> TimePointSec {
        TimePointSec::from_ticks((seconds(time).wrapping_add(by)) as _)
    }

    pub fn begin_pause(r: &mut AuthRecord, now: TimePointSec) {
        r.state = AccountState::Paused;
        r.stateSince = Some(now);
        r.stateUntil = Some(plus(now, r.pauseSeconds as i64));
        for prior in &mut r.priorOwners {
            prior.expires = plus(prior.expires, r.pauseSeconds as i64);
        }
    }

    pub fn end_pause_at(r: &mut AuthRecord, now: TimePointSec) {
        if let Some(until) = r.stateUntil {
            if seconds(now) < seconds(until) {
                let unused = seconds(until).wrapping_sub(seconds(now));
                for prior in &mut r.priorOwners {
                    prior.expires = plus(prior.expires, unused.wrapping_neg());
                }
            }
        }
        r.state = AccountState::Normal;
        r.stateSince = None;
        r.stateUntil = None;
    }

    pub fn apply_pending(r: &mut AuthRecord, when: TimePointSec, confirmed: bool) {
        let Some(change) = r.pending.take() else {
            return;
        };
        match change.kind {
            ChangeKind::OwnerKeys => {
                if !confirmed {
                    r.priorOwners.push(PriorOwnerKey {
                        verifier: r.owner.verifier,
                        key: r.owner.key.clone(),
                        seq: r.owner.seq,
                        expires: plus(when, r.freezeSeconds as i64),
                        paused: false,
                    });
                }
                r.owner = change.owner.unwrap();
                r.active = change.active.unwrap();
            }
            ChangeKind::Partner => r.partner = change.partner,
            ChangeKind::Delays => {
                r.pauseSeconds = change.pauseSeconds.unwrap();
                r.freezeSeconds = change.freezeSeconds.unwrap();
            }
        }
    }

    /// The record as it is at `now`
    pub fn effective(mut r: AuthRecord, now: TimePointSec) -> AuthRecord {
        if r.state == AccountState::Paused {
            if let Some(ended) = r.stateUntil {
                if seconds(now) >= seconds(ended) {
                    end_pause_at(&mut r, ended);
                    apply_pending(&mut r, ended, false);
                }
            }
        }
        if r.state != AccountState::Frozen {
            r.priorOwners
                .retain(|prior| seconds(prior.expires) > seconds(now));
        }
        r
    }
}

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "auth-sig", tables = "tables")]
pub mod service {
    use crate::machine::*;
    use crate::tables::*;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::auth_sig::{
        AccountState, AuthKey, AuthSigUi, Change, ChangeKind, KeySpec, PendingChange, PendingNote,
        RequestNote, Snapshot, SubjectPublicKeyInfo,
    };
    use psibase::services::transact::{self, ServiceMethod};
    use psibase::*;

    const ACCOUNTS: AccountNumber = account!("accounts");
    const TRANSACT: AccountNumber = account!("transact");
    const MIN_PAUSE_SECONDS: u32 = 60 * 60;
    const MIN_FREEZE_SECONDS: u32 = 24 * 60 * 60;
    const MAX_DELAY_SECONDS: u32 = 365 * 24 * 60 * 60;
    const MAX_PRIOR_OWNERS: usize = 3;
    const MAX_RECOVERY_REQUESTS: usize = 8;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn current_time() -> TimePointSec {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let Some(status) = kv_get::<StatusRow, _>(&native, &status_key()).unwrap() else {
            abort_message("missing status record")
        };
        psibase::seconds_of(status.current.time)
    }

    // The name of a key type in the words of a refusal
    fn key_type_name(key_type: KeyType) -> &'static str {
        match key_type {
            KeyType::Secp256k1 => "secp256k1",
            KeyType::Secp256r1 => "P-256",
            KeyType::Secp384r1 => "P-384",
        }
    }

    // A key is stored only with a verifier that accepts it, and only if
    // that verifier is a verify service of this chain; otherwise nothing
    // could ever authorize with it. The table of verifiers
    // (psibase::verifier) says which services may verify a type of key;
    // which of them a chain has is the chain's choice of packages.
    fn resolve(spec: KeySpec) -> AuthKey {
        let Some(default_verifier) = verifier_for(&spec.key.0) else {
            abort_message("unsupported public key")
        };
        let verifier = spec.verifier.unwrap_or(default_verifier);
        check(
            is_allowed_verifier(verifier, &spec.key.0),
            "verifier is not allowed for this type of key",
        );
        let code = kv_get::<CodeRow, _>(
            &KvHandle::new(DbId::Native, &[], KvMode::Read),
            &code_key(verifier),
        )
        .unwrap();
        if !code.is_some_and(|code| {
            code.codeHash != Checksum256::default() && code.flags & CodeRow::IS_VERIFY != 0
        }) {
            abort_message(&format!(
                "this chain has no {verifier} service: {} keys cannot be used here",
                key_type_name(verified_key_type(verifier).unwrap())
            ))
        }
        AuthKey {
            verifier,
            key: spec.key,
            seq: spec.seq,
        }
    }

    fn method(name: &str) -> MethodNumber {
        MethodNumber::from(name)
    }

    // The actions that change who controls the account, or could be used
    // to reach one that does. Only the owner key authorizes them (pause,
    // freeze and proposeRecovery also accept a replaced owner key).
    fn is_control_action(action: &ServiceMethod) -> bool {
        if action.service == get_service() {
            return [
                "setActive",
                "requestOwnerChange",
                "requestPartnerChange",
                "requestDelays",
                "setKeys",
                "pause",
                "freeze",
                "proposeRecovery",
            ]
            .iter()
            .any(|name| action.method == method(name));
        }
        if action.service == ACCOUNTS {
            return action.method == method("setManager") || action.method == method("setOwner");
        }
        if action.service == TRANSACT {
            return action.method == method("runAs");
        }
        // The account's code speaks as the account: setting it, consenting
        // to it and staging it are the owner key's.
        if action.service == account!("setcode") {
            return true;
        }
        false
    }

    fn is_method(action: &ServiceMethod, name: &str) -> bool {
        action.service == get_service() && action.method == method(name)
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Role {
        None,
        Active,
        // A replaced owner key still in the record: its index in priorOwners
        Prior(usize),
        Owner,
    }

    fn claimed(verifier: AccountNumber, key: &SubjectPublicKeyInfo, claims: &[Claim]) -> bool {
        claims
            .iter()
            .any(|claim| claim.service == verifier && claim.rawData[..] == key.0[..])
    }

    // The strongest key of the account that the claims count for. A claim
    // counts for a key only if it carries exactly that key and names the
    // verifier stored with it.
    fn authority(r: &AuthRecord, claims: &[Claim]) -> Role {
        if claimed(r.owner.verifier, &r.owner.key, claims) {
            return Role::Owner;
        }
        for (i, prior) in r.priorOwners.iter().enumerate() {
            if claimed(prior.verifier, &prior.key, claims) {
                return Role::Prior(i);
            }
        }
        if claimed(r.active.verifier, &r.active.key, claims) {
            return Role::Active;
        }
        Role::None
    }

    // The claims of the transaction that the current action is part of. An
    // action that needs a particular key has none outside a transaction.
    fn transaction_claims() -> Vec<Claim> {
        check(
            transact::Wrapper::call().isTransaction(),
            "this action must be part of a signed transaction",
        );
        transact::Wrapper::call().getTransaction().claims
    }

    /// Who is told of a record's changes besides its account: its
    /// recovery partner and the partner a pending change names (the null
    /// account: none)
    #[derive(Clone, Copy)]
    struct Told {
        partner: AccountNumber,
        pending: AccountNumber,
    }

    const NOBODY: Told = Told {
        partner: AccountNumber::new(0),
        pending: AccountNumber::new(0),
    };

    fn told_of(r: &AuthRecord) -> Told {
        let none = AccountNumber::new(0);
        Told {
            partner: r.partner.unwrap_or(none),
            pending: match &r.pending {
                Some(change) if change.kind == ChangeKind::Partner => {
                    change.partner.unwrap_or(none)
                }
                _ => none,
            },
        }
    }

    struct Loaded {
        table: AuthTable,
        record: AuthRecord, // as of now
        now: TimePointSec,
        before: Told, // of the record as it was loaded
    }

    fn load(account: AccountNumber) -> Loaded {
        let table = AuthTable::read_write();
        let Some(row) = table.get_index_pk().get(&account) else {
            abort_message("account has no keys")
        };
        let now = current_time();
        let record = effective(row, now);
        Loaded {
            table,
            before: told_of(&record),
            record,
            now,
        }
    }

    // The sender's record and the key the transaction was signed with, for
    // an action that changes the record: THE OWNER'S TO DO
    // (gofractally/psibase#2593), in whichever of the account's slots this
    // service sits.
    fn load_own() -> (Loaded, Role) {
        transact::require_owner_authority();
        let loaded = load(get_sender());
        let role = authority(&loaded.record, &transaction_claims());
        (loaded, role)
    }

    fn require_owner(role: Role) {
        check(role == Role::Owner, "this action requires the owner key");
    }

    fn require_normal(r: &AuthRecord) {
        check(r.state != AccountState::Paused, "account is paused");
        check(r.state != AccountState::Frozen, "account is frozen");
    }

    fn require_partner(r: &AuthRecord) {
        check(
            r.partner == Some(get_sender()),
            "sender is not the recovery partner of this account",
        );
    }

    fn recovery_requests(table: &RecoveryTable, account: AccountNumber) -> Vec<RecoveryRequest> {
        table
            .get_index_pk()
            .range((account, 0)..=(account, u32::MAX))
            .collect()
    }

    fn erase_recovery_requests(account: AccountNumber) {
        let table = RecoveryTable::read_write();
        for row in recovery_requests(&table, account) {
            table.remove(&row);
        }
    }

    /// The UI event (gofractally/psibase#2593): an action changed the
    /// record of `account`. Told to the account and to its recovery
    /// partner, the one before the action and the one after it (each
    /// once). Called after the rows were written.
    fn changed(
        r: &AuthRecord,
        now: TimePointSec,
        before: Told,
        what: Change,
        request: Option<RequestNote>,
    ) {
        let after = told_of(r);
        AuthSigUi::Changed {
            account: r.account,
            what,
            now: Some(Snapshot {
                time: now,
                state: r.state,
                pauseSeconds: r.pauseSeconds,
                freezeSeconds: r.freezeSeconds,
                partner: r.partner,
                stateSince: r.stateSince,
                stateUntil: r.stateUntil,
                pending: r.pending.as_ref().map(|change| PendingNote {
                    kind: change.kind,
                    requested: change.requested,
                    partner: change.partner,
                    pauseSeconds: change.pauseSeconds,
                    freezeSeconds: change.freezeSeconds,
                }),
                request,
            }),
        }
        .emit(&each_once(&[
            r.account,
            after.partner,
            after.pending,
            before.partner,
            before.pending,
        ]));
    }

    /// [`changed`] for a record that was loaded
    fn record_changed(a: &Loaded, what: Change) {
        changed(&a.record, a.now, a.before, what, None);
    }

    // A pending change pauses the account.
    fn request(own: &mut Loaded, role: Role, mut change: PendingChange) {
        require_owner(role);
        require_normal(&own.record);
        change.requested = own.now;
        let what = match change.kind {
            ChangeKind::OwnerKeys => Change::OwnerChangeRequested,
            ChangeKind::Partner => Change::PartnerChangeRequested,
            ChangeKind::Delays => Change::DelaysRequested,
        };
        own.record.pending = Some(change);
        begin_pause(&mut own.record, own.now);
        own.table.put(&own.record).unwrap();
        record_changed(own, what);
    }

    fn change(kind: ChangeKind) -> PendingChange {
        PendingChange {
            kind,
            owner: None,
            active: None,
            partner: None,
            pauseSeconds: None,
            freezeSeconds: None,
            requested: TimePointSec::from_ticks(0),
        }
    }

    fn install(account: &mut Loaded, owner: AuthKey, active: AuthKey) {
        let r = &mut account.record;
        r.owner = owner;
        r.active = active;
        r.priorOwners.clear();
        r.pending = None;
        r.state = AccountState::Normal;
        r.stateSince = None;
        r.stateUntil = None;
        account.table.put(r).unwrap();
        erase_recovery_requests(r.account);
        record_changed(account, Change::Unfrozen);
    }

    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        let Some(row) = AuthTable::read().get_index_pk().get(&sender) else {
            abort_message("sender does not have a public key")
        };
        let r = effective(row, current_time());
        let key = authority(&r, &claims);
        // An owner key, current or replaced
        let any_owner = matches!(key, Role::Owner | Role::Prior(_));
        match r.state {
            AccountState::Normal => match key {
                Role::Owner => true,
                Role::Active => !is_control_action(&action),
                Role::Prior(prior) => {
                    is_method(&action, "freeze")
                        || (is_method(&action, "pause") && !r.priorOwners[prior].paused)
                }
                Role::None => false,
            },
            AccountState::Paused => any_owner && is_method(&action, "freeze"),
            AccountState::Frozen => any_owner && is_method(&action, "proposeRecovery"),
        }
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        // Anyone with keys in the AuthTable may use AuthSig
        check(
            AuthTable::read().get_index_pk().get(&user).is_some(),
            "sender does not have a public key",
        );
    }

    #[action]
    fn newAccount(
        name: AccountNumber,
        owner: KeySpec,
        active: KeySpec,
        partner: Option<AccountNumber>,
    ) {
        // The partner is who the caller names: the rules of requestPartnerChange.
        if let Some(partner) = partner {
            check(
                partner != name,
                "an account cannot be its own recovery partner",
            );
            check(
                accounts::Wrapper::call().exists(partner),
                "recovery partner does not exist",
            );
        }
        let table = AuthTable::read_write();
        let owner = resolve(owner);
        let active = resolve(active);
        let record = AuthRecord::new(name, owner, active, partner);
        table.put(&record).unwrap();
        // Aborts, and with it the record above, if the account exists.
        accounts::Wrapper::call().newAccount(name, get_service(), NewAccountMode::RequireNew);
        erase_recovery_requests(name);
        changed(&record, current_time(), NOBODY, Change::Keys, None);
    }

    #[action]
    fn setKeys(owner: KeySpec, active: KeySpec) {
        let sender = get_sender();
        // The owner's to do (gofractally/psibase#2593)
        transact::require_owner_authority();
        // An account that uses this service, as its manager or as its
        // owner, changes its keys through the owner key and the pending
        // path, never by overwriting the record.
        check(
            accounts::Wrapper::call().getAuthOf(sender) != get_service()
                && accounts::Wrapper::call().getOwnerOf(sender) != get_service(),
            "account already uses auth-sig: use setActive or requestOwnerChange",
        );
        let table = AuthTable::read_write();
        // (read for the event: a record that is replaced had a partner,
        // who sees the account go)
        let now = current_time();
        let before = match table.get_index_pk().get(&sender) {
            Some(old) => told_of(&effective(old, now)),
            None => NOBODY,
        };
        let owner = resolve(owner);
        let active = resolve(active);
        let record = AuthRecord::new(sender, owner, active, None);
        table.put(&record).unwrap();
        erase_recovery_requests(sender);
        changed(&record, now, before, Change::Keys, None);
    }

    #[action]
    fn setActive(active: KeySpec) {
        let (mut own, role) = load_own();
        require_owner(role);
        require_normal(&own.record);
        let next = resolve(active);
        // (the key that is there already: written, nobody told)
        let same = next == own.record.active;
        own.record.active = next;
        own.table.put(&own.record).unwrap();
        if !same {
            record_changed(&own, Change::Active);
        }
    }

    #[action]
    fn requestOwnerChange(owner: KeySpec, active: KeySpec) {
        let (mut own, role) = load_own();
        require_owner(role);
        require_normal(&own.record);
        // Each change that takes effect unconfirmed leaves a replaced key
        // with a freeze window.
        check(
            own.record.priorOwners.len() < MAX_PRIOR_OWNERS,
            "too many owner key changes within the freeze window",
        );
        let mut pending = change(ChangeKind::OwnerKeys);
        pending.owner = Some(resolve(owner));
        pending.active = Some(resolve(active));
        request(&mut own, role, pending);
    }

    #[action]
    fn requestPartnerChange(partner: Option<AccountNumber>) {
        let (mut own, role) = load_own();
        if let Some(partner) = partner {
            check(
                partner != own.record.account,
                "an account cannot be its own recovery partner",
            );
            check(
                accounts::Wrapper::call().exists(partner),
                "recovery partner does not exist",
            );
        }
        let mut pending = change(ChangeKind::Partner);
        pending.partner = partner;
        request(&mut own, role, pending);
    }

    #[action]
    fn requestDelays(pauseSeconds: u32, freezeSeconds: u32) {
        let (mut own, role) = load_own();
        check(
            (MIN_PAUSE_SECONDS..=MAX_DELAY_SECONDS).contains(&pauseSeconds),
            "pause length out of range",
        );
        check(
            (MIN_FREEZE_SECONDS..=MAX_DELAY_SECONDS).contains(&freezeSeconds),
            "freeze window out of range",
        );
        let mut pending = change(ChangeKind::Delays);
        pending.pauseSeconds = Some(pauseSeconds);
        pending.freezeSeconds = Some(freezeSeconds);
        request(&mut own, role, pending);
    }

    #[action]
    fn pause() {
        let (mut own, role) = load_own();
        require_normal(&own.record);
        if let Role::Prior(index) = role {
            let prior = &mut own.record.priorOwners[index];
            check(!prior.paused, "a replaced owner key may pause only once");
            prior.paused = true;
        } else {
            require_owner(role);
        }
        begin_pause(&mut own.record, own.now);
        own.table.put(&own.record).unwrap();
        record_changed(&own, Change::Paused);
    }

    #[action]
    fn freeze() {
        let (mut own, role) = load_own();
        check(
            matches!(role, Role::Owner | Role::Prior(_)),
            "this action requires an owner key",
        );
        let r = &mut own.record;
        check(r.state != AccountState::Frozen, "account is frozen");
        // Whatever was pending must not take effect: the freeze may be the
        // owner's answer to exactly that request.
        r.pending = None;
        r.state = AccountState::Frozen;
        r.stateSince = Some(own.now);
        r.stateUntil = None;
        own.table.put(r).unwrap();
        record_changed(&own, Change::Frozen);
    }

    #[action]
    fn proposeRecovery(owner: KeySpec, active: KeySpec) -> u32 {
        let (mut own, role) = load_own();
        check(
            matches!(role, Role::Owner | Role::Prior(_)),
            "this action requires an owner key",
        );
        let r = &mut own.record;
        check(r.state == AccountState::Frozen, "account is not frozen");
        let signed_by = match role {
            Role::Prior(index) => {
                let prior = &r.priorOwners[index];
                AuthKey {
                    verifier: prior.verifier,
                    key: prior.key.clone(),
                    seq: prior.seq,
                }
            }
            _ => r.owner.clone(),
        };
        let requests = RecoveryTable::read_write();
        // Bounded: the oldest give way.
        let existing = recovery_requests(&requests, r.account);
        let mut i = 0;
        while i + MAX_RECOVERY_REQUESTS <= existing.len() {
            requests.remove(&existing[i]);
            i += 1;
        }
        let id = r.nextRequestId;
        r.nextRequestId = r.nextRequestId.wrapping_add(1);
        let owner = resolve(owner);
        let active = resolve(active);
        requests
            .put(&RecoveryRequest {
                account: r.account,
                id,
                owner,
                active,
                signedBy: signed_by,
                time: own.now,
            })
            .unwrap();
        own.table.put(r).unwrap();
        changed(
            &own.record,
            own.now,
            own.before,
            Change::RecoveryProposed,
            Some(RequestNote { id, time: own.now }),
        );
        id
    }

    #[action]
    fn confirm(account: AccountNumber) {
        let mut a = load(account);
        require_partner(&a.record);
        check(
            a.record.state == AccountState::Paused && a.record.pending.is_some(),
            "account has no pending change",
        );
        apply_pending(&mut a.record, a.now, true);
        end_pause_at(&mut a.record, a.now);
        a.table.put(&a.record).unwrap();
        record_changed(&a, Change::ChangeConfirmed);
    }

    #[action]
    fn reject(account: AccountNumber) {
        let mut a = load(account);
        require_partner(&a.record);
        check(
            a.record.state == AccountState::Paused && a.record.pending.is_some(),
            "account has no pending change",
        );
        a.record.pending = None;
        end_pause_at(&mut a.record, a.now);
        a.table.put(&a.record).unwrap();
        record_changed(&a, Change::ChangeRejected);
    }

    #[action]
    fn endPause(account: AccountNumber) {
        let mut a = load(account);
        require_partner(&a.record);
        check(
            a.record.state == AccountState::Paused,
            "account is not paused",
        );
        check(
            a.record.pending.is_none(),
            "account has a pending change: confirm or reject it",
        );
        end_pause_at(&mut a.record, a.now);
        a.table.put(&a.record).unwrap();
        record_changed(&a, Change::PauseEnded);
    }

    #[action]
    fn unfreeze(account: AccountNumber, requestId: u32) {
        let mut a = load(account);
        require_partner(&a.record);
        check(
            a.record.state == AccountState::Frozen,
            "account is not frozen",
        );
        let Some(request) = RecoveryTable::read()
            .get_index_pk()
            .get(&(account, requestId))
        else {
            abort_message("recovery request not found")
        };
        install(&mut a, request.owner, request.active);
    }

    #[action]
    fn rejectRecovery(account: AccountNumber, requestId: u32) {
        let a = load(account);
        require_partner(&a.record);
        let requests = RecoveryTable::read_write();
        let Some(request) = requests.get_index_pk().get(&(account, requestId)) else {
            abort_message("recovery request not found")
        };
        requests.remove(&request);
        changed(
            &a.record,
            a.now,
            a.before,
            Change::RecoveryRejected,
            Some(RequestNote {
                id: request.id,
                time: request.time,
            }),
        );
    }

    #[action]
    fn unfreezeWith(account: AccountNumber, owner: KeySpec, active: KeySpec) {
        let mut a = load(account);
        require_partner(&a.record);
        check(
            a.record.state == AccountState::Frozen,
            "account is not frozen",
        );
        let owner = resolve(owner);
        let active = resolve(active);
        install(&mut a, owner, active);
    }

    #[action]
    fn refresh(account: AccountNumber) {
        let a = load(account);
        a.table.put(&a.record).unwrap();
    }

    #[action]
    fn getRecord(account: AccountNumber) -> Option<AuthRecord> {
        let row = AuthTable::read().get_index_pk().get(&account)?;
        Some(effective(row, current_time()))
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber, method: Option<ServiceMethod>) -> Vec<AccountNumber> {
        Vec::new()
    }

    #[action]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        if !authorizers.contains(&sender) {
            return false;
        }
        // The sender approved, but through a route that does not say with
        // which key. That is enough for what the active key may do, and
        // for nothing else.
        if method.as_ref().is_some_and(is_control_action) {
            return false;
        }
        let Some(row) = AuthTable::read().get_index_pk().get(&sender) else {
            return false;
        };
        effective(row, current_time()).state == AccountState::Normal
    }

    #[action]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        rejecters.contains(&sender)
    }
}
