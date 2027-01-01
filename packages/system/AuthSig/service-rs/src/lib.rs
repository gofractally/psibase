//! The `auth-sig` service: the auth service for accounts controlled by
//! keys. The state machine of an account is written out in the C++ build
//! (`../../src/AuthSig.cpp`, `../../include/services/system/AuthSig.hpp`),
//! and this build has its tables, rows, order of checks and texts, with
//! one difference until that build has moved: a stored key's `verifier` is
//! the hash of its checker's CODE, all 32 bytes of it, a claim counts for
//! a key by that hash, and the service holds that code
//! (doc/consensus/claims-build.md, 3.3 and H.6).

#[psibase::service_tables]
pub mod tables {
    use psibase::services::auth_sig::{AccountState, AuthKey, PendingChange, PriorOwnerKey};
    use psibase::*;

    pub const DEFAULT_PAUSE_SECONDS: u32 = 24 * 60 * 60;
    pub const DEFAULT_FREEZE_SECONDS: u32 = 7 * 24 * 60 * 60;

    #[table(name = "AuthTable", index = 0)]
    #[allow(non_snake_case)]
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
    #[allow(non_snake_case)]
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

/// What the service tells a page (gofractally/psibase#2712): its UI events.
/// Declarations only; who is told of what is at `changed`, in the service.
pub mod ui {
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum AuthSigUi {
        /// WHAT IS STORED OF `account` CHANGED: its record, or the sets
        /// of new keys that wait for its partner while it is frozen.
        /// Emitted once by an action that changed it, and by none that
        /// is refused. Not public: sent to the account, and to its
        /// recovery partner where the action changes something the
        /// partner's two lists show or what the partner may act on (the
        /// table at `changed`).
        ///
        /// IT NAMES THE ACCOUNT AND CARRIES NOTHING OF THE RECORD, on
        /// purpose, and in this it differs from auth-multi's events,
        /// which carry what changed whole. An event's data is at most
        /// 2048 bytes, and a record with its 8 sets of new keys (three
        /// keys each), a pending change and the replaced owner keys does
        /// not fit. So a reader that holds the account reads it again,
        /// by the one prepared request, at the event's block. Do not
        /// "complete" this event with members of the record: what fits
        /// today stops fitting with the next key type.
        ///
        /// NOTHING IS SAID AS TIME PASSES. A pause that runs out, the
        /// change that takes effect with it and a replaced owner key
        /// that expires are no action, so no event says them: an answer
        /// carries the times, and a view shows them. The first action
        /// that then writes the record says it.
        #[bit(0)]
        Changed { account: AccountNumber },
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
#[psibase::service(
    name = "auth-sig",
    tables = "tables",
    ui_events = "crate::ui::AuthSigUi"
)]
pub mod service {
    use crate::machine::*;
    use crate::tables::*;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::auth_sig::{
        AccountState, AuthKey, ChangeKind, KeySpec, PendingChange, SubjectPublicKeyInfo,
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
    // that verifier holds code this chain runs; otherwise nothing could
    // ever authorize with it. The table of verifiers (psibase::verifier)
    // says which services may verify a type of key; which of them a chain
    // has is the chain's choice of packages.
    //
    // WHAT IS STORED WITH THE KEY IS THE HASH OF THAT CODE, not the
    // verifier's account (doc/consensus/claims-build.md, 3.3, checks K1 to
    // K3): the key goes on being checked by the code it was stored with,
    // whatever its verifier's account is given later. Storing the key
    // again takes the hash of the code the account holds then.
    fn resolve(spec: KeySpec) -> AuthKey {
        let Some(default_verifier) = verifier_for(&spec.key.0) else {
            abort_message("unsupported public key")
        };
        let verifier = spec.verifier.unwrap_or(default_verifier);
        check(
            is_allowed_verifier(verifier, &spec.key.0),
            "verifier is not allowed for this type of key",
        );
        let Some(code) = checker_code(verifier) else {
            abort_message(&format!(
                "this chain has no {verifier} service: {} keys cannot be used here",
                key_type_name(verified_key_type(verifier).unwrap())
            ))
        };
        // This service holds the code from here on, so that the key can be
        // checked whatever the verifier's account is given later.
        hold_checker_code(&code);
        AuthKey {
            verifier: code.codeHash,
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
    //
    // What is asked about may be a PATTERN (a consent: the allowedActions
    // of transact::runAs), in which no service is any service and no
    // method any method. A pattern that can match a control action is one
    // (gofractally/psibase#2666).
    //
    // (A pattern is put to isAuthSys only. checkAuthSys is asked about an
    // action that is sent, or, for a login, about no action at all: that
    // is not a pattern.)
    //
    // THE RECORD ANOTHER AUTH SERVICE WILL GO BY NEEDS THE OWNER KEY
    // (gofractally/psibase#3661). THE RULE: an action by which an auth
    // service takes or replaces, on the sender's word alone, the record
    // it will go by for an account that is not under it, is a control
    // action in every other auth service's list. An action that asks a
    // key of the record already in wait is not. On this list by it:
    // `auth-multi`'s `setRecord` and `setDefiner` (the members, or who
    // answers them), `auth-dyn`'s `set_mgmt` (the manager) and, from
    // before, `auth-delg`'s `setOwner` (the owner). Sent with the active
    // key, each would write who has the account from the moment it is
    // moved there by a `setAuthServ` that does not write that record in
    // the same transaction. NOT ON IT: `auth-any`'s `setHost`. The rule is
    // about a record that decides, in a block, whom the account answers
    // to, and `auth-any`'s bytes decide nothing there.
    //
    // (The rule's second sentence is why another auth service's list has
    // `setKeys` of this service and not the seven other actions that
    // change the sender's own record here: each of those asks an owner
    // key of the record in wait. And a record in wait has a second maker:
    // the one an account left at a service when it went to another. A
    // move back puts it in force again with nothing more asked at that
    // service; the move is `setAuthServ`, which is on this list.)
    //
    // THE LIST GOES BY SERVICE AND METHOD, and does not read whose record
    // an action writes. So an account under this service that is the
    // definer or the manager of ANOTHER account needs its owner key to
    // send `setDefiner` or `set_mgmt` for it: handing on who decides for
    // another account is the owner key's for a definer or a manager too.
    // (`setRecord` is taken from the account itself alone.)
    //
    // NOR DOES IT READ AS WHOM AN ACTION IS SENT: it is this service's
    // answer wherever it is asked about its account, and on four roads
    // that is about an action sent as ANOTHER account: (a) a shared
    // account's own transaction, signed with its members' keys, is put by
    // `auth-multi` to the auth service of each member that is an account,
    // one key at a time; (b) a member so asked may itself be a shared
    // account; (c) what an account under `auth-delg` sends is put to its
    // owner's auth service; (d) what is sent as an account under the
    // producers service is put to each producer's auth service. On (a),
    // (c) and (d) the member, the owner or the producer that is under
    // this service counts by its owner key alone for an action of this
    // list, as it always did for `setAuthServ`: on (a), for the shared
    // account's `setRecord` and `setDefiner` and for `auth-dyn`'s
    // `set_mgmt`, while `inviteMembers`, which is not on this list, still
    // takes its active key. (On (b) the member answers by `auth-multi`'s
    // list.) ROAD (a) IS TIGHTER THAN THE ROAD OF A PROPOSAL, which this
    // list does not reach: `auth-multi`'s `approve` reads no claim and is
    // on no list, so by a proposal, or by `inviteMembers` and
    // `acceptInvite` and then the new members' own keys, members' ACTIVE
    // keys carry a change of control of the shared account.
    //
    // THE LIST BINDS WHO MANAGES AN ACCOUNT: its keys, and a sub-account
    // that acts as it. IT DOES NOT BIND THE ACCOUNT'S OWNER: the key the
    // accounts service keeps for an account that has one
    // (`accounts::ownerOf`; no key of the record kept here). The owner's
    // entry, `transact::asOwner`, runs an action as the account on that
    // key's word. For an action of a transaction that is `asOwner`, the
    // check of its sender (`check_auth` in
    // `packages/system/Transact/service-rs/src/state.rs`) asks
    // `accounts::ownerAuth` with the transaction's claims, and asks no
    // auth service. So this service is not asked about what an owner
    // sends through the entry, an action of this list or any other.
    // What an action asks by itself when it runs, it asks there too:
    // the seven actions that change the record here ask an owner key of
    // the record. And taking an owner (`accounts::claimOwner`) is on the
    // list: the active key gives the account none.
    //
    // THE LIST IS READ BY THE TESTS, between the two lines that mark it:
    // an arm a service, and the names of its actions in quotes. A name
    // that is added here needs its case there.
    fn is_control_pattern(action: &ServiceMethod) -> bool {
        if action.service.value == 0 {
            return true;
        }
        let any = action.method.value == 0;
        // control list: begin
        if action.service == get_service() {
            return any
                || [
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
        // (`setActAs`: who may act as the account is who controls it)
        if action.service == ACCOUNTS {
            return any
                || ["setAuthServ", "setActAs", "claimOwner"]
                    .iter()
                    .any(|name| action.method == method(name));
        }
        if action.service == TRANSACT {
            return any || action.method == method("runAs");
        }
        // Who owns an account under auth-delg: sent as an account this
        // one owns, it is put to this account.
        if action.service == account!("auth-delg") {
            return any || action.method == method("setOwner");
        }
        if action.service == account!("auth-multi") {
            return any
                || ["setRecord", "setDefiner"]
                    .iter()
                    .any(|name| action.method == method(name));
        }
        if action.service == account!("auth-dyn") {
            return any || action.method == method("set_mgmt");
        }
        // control list: end
        false
    }

    fn is_control_action(action: &ServiceMethod) -> bool {
        action.service.value != 0 && action.method.value != 0 && is_control_pattern(action)
    }

    fn is_method(action: &ServiceMethod, name: &str) -> bool {
        action.service == get_service() && action.method == method(name)
    }

    // The roles the claims of a transaction hold in an account's record.
    // One pair (hash, key) can be in the record more than once, most plainly
    // as the active key and as a replaced owner key (an owner key change
    // that keeps the old key as the active key): a claim for it holds
    // every one of those roles, and may do what any of them may
    // (gofractally/psibase#3322).
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Roles {
        owner: bool,
        // A replaced owner key still in the record: its index in
        // priorOwners (the first one the claims count for)
        prior: Option<usize>,
        active: bool,
    }

    impl Roles {
        // An owner key, current or replaced
        fn any_owner(&self) -> bool {
            self.owner || self.prior.is_some()
        }
    }

    fn claimed(verifier: &Checksum256, key: &SubjectPublicKeyInfo, claims: &[Claim]) -> bool {
        claims
            .iter()
            .any(|claim| claim.verifier == *verifier && claim.rawData[..] == key.0[..])
    }

    // The keys of the account that the claims count for: every role, not
    // the strongest one alone. A claim counts for a key only if it carries
    // exactly that key and names the code stored with it, by all 32 bytes
    // of its hash.
    fn authority(r: &AuthRecord, claims: &[Claim]) -> Roles {
        Roles {
            owner: claimed(&r.owner.verifier, &r.owner.key, claims),
            prior: r
                .priorOwners
                .iter()
                .position(|prior| claimed(&prior.verifier, &prior.key, claims)),
            active: claimed(&r.active.verifier, &r.active.key, claims),
        }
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

    struct Loaded {
        table: AuthTable,
        record: AuthRecord, // as of now
        now: TimePointSec,
        // What was stored when the action began
        stored: AuthRecord,
        // A pause had run out by then and no action had written it: what
        // was stored still said paused
        ended: bool,
    }

    // A KEY OF THE ACCOUNT WAS REPLACED, or will be without another action
    // (gofractally/psibase#2671): what was approved with the account's
    // authority before does not carry over. Services that remember
    // approvals (staged-tx) count one only while the account's authSequence
    // is what it was. Accounts acts on this only for an account whose auth
    // service this is; for any other it does nothing, and the change of the
    // keys goes on.
    //
    // A SIGN-IN IS KEPT THE SAME WAY (gofractally/psibase#2817): a sign-in
    // token is the account only while the account's authSequence is what
    // it was when the token was made. So this is also called where no key
    // is replaced and the account stops signing anybody in: at a freeze,
    // and where a pause begins (`pause`, and the request of any change).
    // What makes a new sign-in refused ends the ones made before.
    fn keys_changed(account: AccountNumber) {
        accounts::Wrapper::call().incAuthSeq(account);
    }
    fn same_keys(a: &AuthRecord, b: &AuthRecord) -> bool {
        a.owner == b.owner && a.active == b.active
    }

    fn load(account: AccountNumber) -> Loaded {
        let table = AuthTable::read_write();
        let Some(row) = table.get_index_pk().get(&account) else {
            abort_message("account has no keys")
        };
        let now = current_time();
        let record = effective(row.clone(), now);
        // An owner key change took effect by time, and this is the first
        // action to see it: it is written here, and counted.
        if !same_keys(&row, &record) {
            table.put(&record).unwrap();
            keys_changed(account);
        }
        let ended = row.state != record.state;
        Loaded {
            table,
            record,
            now,
            stored: row,
            ended,
        }
    }

    // The sender's record and the roles of the keys the transaction was
    // signed with
    fn load_own() -> (Loaded, Roles) {
        let loaded = load(get_sender());
        let role = authority(&loaded.record, &transaction_claims());
        (loaded, role)
    }

    fn require_owner(role: Roles) {
        check(role.owner, "this action requires the owner key");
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

    // A pending change pauses the account.
    fn request(own: &mut Loaded, role: Roles, mut change: PendingChange) {
        require_owner(role);
        require_normal(&own.record);
        change.requested = own.now;
        own.record.pending = Some(change);
        begin_pause(&mut own.record, own.now);
        own.table.put(&own.record).unwrap();
        // The account is paused from here and signs nobody in while the
        // pause lasts: what was given under its keys before ends here,
        // whatever the change is. For a change of the owner key this is
        // also the count of the new key: the owner key decided the change
        // now, and no action runs when it takes effect.
        keys_changed(own.record.account);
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
        keys_changed(r.account);
    }

    // WHAT IS STORED OF AN ACCOUNT CHANGED, AND WHO IS TOLD (the UI event
    // `Changed`, gofractally/psibase#2712). The account always. Its
    // recovery partner wherever the action changes something the
    // partner's two lists show (the accounts that name it, and those of
    // them that wait for it; an account is listed with its whole record,
    // and both lists are read by what is STORED) or what the partner may
    // act on:
    //
    //   newAccount, newNamed     the partner it names, if it names one
    //   setKeys                  the partner of a record it replaces, if
    //                            that had one (the account leaves its list)
    //   setActive, requestOwnerChange, requestPartnerChange,
    //   requestDelays, pause, freeze, proposeRecovery, reject, endPause,
    //   unfreeze, rejectRecovery, unfreezeWith
    //                            the partner
    //   confirm                  the partner; where it made another
    //                            account the partner, that account and
    //                            then the partner before, once
    //   refresh                  nobody at all where what is stored is as
    //                            it was; else nobody else
    //   any of them that is the first to see that a pause ran out
    //                            the partner now, and the partner as it
    //                            was stored if that is another account
    //
    // "The partner" is the one in the record as the action leaves it: a
    // partner that is only asked for (`requestPartnerChange`) is told
    // nothing until it is the partner. One event, and its readers in this
    // order: the account, the partner now, the partner before.
    //
    // `setActive` is the account's own business and tells the partner all
    // the same: the partner's list shows the account's active key, and a
    // list that shows a key which is no longer the account's is a wrong
    // fact on a page about keys. `refresh` that only writes away a
    // replaced owner key that expired tells the account alone: no list
    // showed that key any more, an answer leaves an expired one out.
    //
    // `partners`: whether the partners are told. `was`, `is`: the partner
    // in what was stored when the action began, and in what it leaves.
    fn changed(
        account: AccountNumber,
        was: Option<AccountNumber>,
        is: Option<AccountNumber>,
        partners: bool,
    ) {
        use psibase::UiEvents;
        let mut told = vec![account];
        if partners {
            told.extend(is);
            if was != is {
                told.extend(was);
            }
        }
        crate::ui::AuthSigUi::Changed { account }.emit(&told);
    }

    impl Loaded {
        // `changed` for an account that was loaded. Whatever the action,
        // the partners are told when it is the first to see that a pause
        // ran out: with its write the account leaves the list of those
        // that wait, and a partner that was pending is the partner.
        fn changed(&self, partners: bool) {
            changed(
                self.record.account,
                self.stored.partner,
                self.record.partner,
                partners || self.ended,
            );
        }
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
        match r.state {
            // What any of the roles the claims hold may do: the owner key
            // everything; the active key what is no control action; a
            // replaced owner key `freeze`, and `pause` once.
            AccountState::Normal => {
                key.owner
                    || (key.active && !is_control_action(&action))
                    || key.prior.is_some_and(|prior| {
                        is_method(&action, "freeze")
                            || (is_method(&action, "pause") && !r.priorOwners[prior].paused)
                    })
            }
            AccountState::Paused => key.any_owner() && is_method(&action, "freeze"),
            AccountState::Frozen => key.any_owner() && is_method(&action, "proposeRecovery"),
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

    /// (A numbered name of this service's own, `auth-sig+1` to
    /// `auth-sig+255`, is refused here in the words `accounts` has for a
    /// numbered name: `accounts` lets a base make its numbered names, and
    /// the base it would see is this service, whoever asked.)
    #[action]
    fn newAccount(
        name: AccountNumber,
        owner: KeySpec,
        active: KeySpec,
        partner: Option<AccountNumber>,
    ) {
        create_account(name, None, owner, active, partner);
    }

    #[action]
    fn newNamed(name: String, owner: KeySpec, active: KeySpec, partner: Option<AccountNumber>) {
        let Ok(id) = AccountNumber::from_exact(&name) else {
            abort_message("expected a hashed account name")
        };
        check(
            psibase::is_account_name(&name) && id.is_hashed(),
            "expected a hashed account name",
        );
        create_account(id, Some(name), owner, active, partner);
    }

    fn create_account(
        name: AccountNumber,
        spelling: Option<String>,
        owner: KeySpec,
        active: KeySpec,
        partner: Option<AccountNumber>,
    ) {
        // A numbered name is its base's to make: `accounts` asks that the
        // sender be the base, and the sender it sees here is this service.
        // So a numbered name of this service's own would be made for
        // whoever asks. It is nobody's to make here.
        if name.is_subaccount() && name.base() == get_service() {
            abort_message("Subaccounts can only be created by the primary account");
        }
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
        table
            .put(&AuthRecord::new(name, owner, active, partner))
            .unwrap();
        // Aborts, and with it the record above, if the account exists.
        if let Some(spelling) = spelling {
            accounts::Wrapper::call().newNamed(spelling, get_service(), NewAccountMode::RequireNew);
        } else {
            accounts::Wrapper::call().newAccount(name, get_service(), NewAccountMode::RequireNew);
        }
        erase_recovery_requests(name);
        changed(name, None, partner, true);
    }

    #[action]
    fn setKeys(owner: KeySpec, active: KeySpec) {
        let sender = get_sender();
        // An account that uses this service changes its keys through the
        // owner key and the pending path, never by overwriting the record.
        check(
            accounts::Wrapper::call().getAuthOf(sender) != get_service(),
            "account already uses auth-sig: use setActive or requestOwnerChange",
        );
        let table = AuthTable::read_write();
        // The partner of a record this replaces: one the account left
        // here when it went to another auth service.
        let was = table
            .get_index_pk()
            .get(&sender)
            .and_then(|row| row.partner);
        let owner = resolve(owner);
        let active = resolve(active);
        table
            .put(&AuthRecord::new(sender, owner, active, None))
            .unwrap();
        erase_recovery_requests(sender);
        changed(sender, was, None, true);
    }

    #[action]
    fn setActive(active: KeySpec) {
        let (mut own, role) = load_own();
        require_owner(role);
        require_normal(&own.record);
        own.record.active = resolve(active);
        own.table.put(&own.record).unwrap();
        keys_changed(own.record.account);
        own.changed(true);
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
        own.changed(true);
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
        own.changed(true);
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
        own.changed(true);
    }

    #[action]
    fn pause() {
        let (mut own, role) = load_own();
        require_normal(&own.record);
        // The owner key pauses as often as it likes; a replaced owner key
        // that is not also the owner key, once.
        match role.prior {
            Some(index) if !role.owner => {
                let prior = &mut own.record.priorOwners[index];
                check(!prior.paused, "a replaced owner key may pause only once");
                prior.paused = true;
            }
            _ => require_owner(role),
        }
        own.changed(true);
        begin_pause(&mut own.record, own.now);
        own.table.put(&own.record).unwrap();
        // A paused account signs nobody in: the sign-ins made before the
        // pause end with it, as what was approved before does.
        keys_changed(own.record.account);
    }

    #[action]
    fn freeze() {
        let (mut own, role) = load_own();
        check(role.any_owner(), "this action requires an owner key");
        let r = &mut own.record;
        check(r.state != AccountState::Frozen, "account is frozen");
        changed(r.account, own.stored.partner, r.partner, true);
        // Whatever was pending must not take effect: the freeze may be the
        // owner's answer to exactly that request.
        r.pending = None;
        r.state = AccountState::Frozen;
        r.stateSince = Some(own.now);
        r.stateUntil = None;
        own.table.put(r).unwrap();
        // A frozen account signs nobody in: the sign-ins made before the
        // freeze end with it, as what was approved before does.
        keys_changed(own.record.account);
    }

    #[action]
    fn proposeRecovery(owner: KeySpec, active: KeySpec) -> u32 {
        let (mut own, role) = load_own();
        check(role.any_owner(), "this action requires an owner key");
        let r = &mut own.record;
        check(r.state == AccountState::Frozen, "account is not frozen");
        // The owner key where the claims count for it; else the replaced
        // owner key they count for.
        let signed_by = match role.prior {
            Some(index) if !role.owner => {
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
        own.changed(true);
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
        let before = a.record.clone();
        apply_pending(&mut a.record, a.now, true);
        end_pause_at(&mut a.record, a.now);
        a.table.put(&a.record).unwrap();
        if !same_keys(&before, &a.record) {
            keys_changed(account);
        }
        a.changed(true);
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
        a.changed(true);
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
        a.changed(true);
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
        a.changed(true);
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
        a.changed(true);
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
        a.changed(true);
    }

    #[action]
    fn refresh(account: AccountNumber) {
        let a = load(account);
        a.table.put(&a.record).unwrap();
        // Nothing is said where what is stored is as it was.
        if psio::to_pssz(&a.stored) != psio::to_pssz(&a.record) {
            a.changed(false);
        }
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
        if method.as_ref().is_some_and(is_control_pattern) {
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
