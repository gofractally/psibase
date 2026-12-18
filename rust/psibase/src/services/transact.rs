use crate::{self as psibase, AccountNumber};

/// Identify a service and method
///
/// An empty `service` or `method` indicates a wildcard.
pub use crate::ServiceMethod;

type CallbackType = u32;

#[derive(
    Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
)]
pub struct AuthTarget {
    sender: AccountNumber,
    action: Option<ServiceMethod>,
}

/// Authenticate actions
///
/// [transact](crate::services::transact::Actions)
/// calls into auth services using `auth_interface` to authenticate
/// senders of top-level actions and uses of
/// [runAs](crate::services::transact::Actions::runAs).
/// Any service may become an auth service by implementing
/// `auth_interface`. Any account may select any service to be
/// its authenticator. Be careful; this allows that service to
/// act on the account's behalf and that service to authorize
/// other accounts and services to act on the account's behalf.
/// It can also can lock out that account. See `AuthSig` (C++)
/// for a canonical example of implementing `auth_interface`.
///
/// This interface can't authenticate non-top-level actions other
/// than [runAs](crate::services::transact::Actions::runAs)
/// actions. Most services shouldn't call or implement
/// `auth_interface`; use `get_sender()` TODO: link.
///
/// Services implement `auth_interface` by defining actions with
/// identical signatures; there is no trait.
#[crate::service(
    name = "i-auth",
    actions = "AuthActions",
    wrapper = "AuthWrapper",
    structs = "auth_action_structs",
    dispatch = false,
    pub_constant = false,
    psibase_mod = "crate"
)]
#[allow(non_snake_case, unused_variables)]
pub mod auth_interface {
    use crate::services::transact::ServiceMethod;

    /// The database is in read-only mode.
    ///
    /// Auth services shouldn't try writing to the database if
    /// readOnly is set. If they do, the transaction will abort.
    /// Auth services shouldn't skip their check based on the
    /// value of the read-only flag. If they do, they'll hurt
    /// their users, either by allowing charging where it
    /// shouldn't be allowed, or by letting actions execute
    /// using the user's auth when they shouldn't.
    pub const READ_ONLY_FLAG: u32 = 0x8000_0000;

    /// Transaction's first authorizer.
    ///
    /// This flag is set when checking the authorization of the
    /// sender of the first action of a transaction.
    pub const FIRST_AUTH_FLAG: u32 = 0x4000_0000;

    /// The service is asked as the account's owner
    /// (gofractally/psibase#2593).
    ///
    /// `transact` asks the owner only, with this flag, for an owner-level
    /// action (`accounts::setManager`, `accounts::setOwner`,
    /// `transact::runAs`, any action an account sends to `setcode`, and
    /// any action it sends to the service that is its manager); for any
    /// other action it asks the manager
    /// without this flag and, only if that answers `false` and an owner is
    /// set, the owner with it. An account with no owner set has one
    /// authority, its manager. A service with no notion of an owner
    /// ignores the flag. A service that may sit in an owner slot guards
    /// its own settings with
    /// [require_owner_authority](crate::services::transact::require_owner_authority).
    pub const OWNER_FLAG: u32 = 0x2000_0000;

    /// Authenticate a top-level action or a `runAs` action
    ///
    /// * `flags`:          0 or more of the flag constants or'ed
    ///                     together.
    /// * `sender`:         The sender being requested for the action
    /// * `action`:         Action to authenticate
    /// * `claims`:         Claims in transaction (e.g. public keys)
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: crate::AccountNumber,
        action: crate::ServiceMethod,
        claims: Vec<crate::Claim>,
    ) -> bool {
        unimplemented!()
    }

    /// Verify that a particular user is allowed to use a
    /// particular auth service. Allows auth services to use user
    /// whitelists.
    ///
    /// Called by Accounts.
    ///
    /// * `user`:  The user being checked
    #[action]
    fn canAuthUserSys(user: crate::AccountNumber) {
        unimplemented!()
    }

    /// Get the accounts this auth service delegates authority to for a sender.
    #[action]
    fn getDlgsSys(
        sender: crate::AccountNumber,
        method: Option<ServiceMethod>,
    ) -> Vec<crate::AccountNumber> {
        unimplemented!()
    }

    /// Check whether a specified set of authorizer accounts are sufficient to authorize sending a
    /// transaction from a specified sender.
    ///
    /// * `sender`: The sender account for the transaction potentially being authorized.
    /// * `authorizers`: The set of accounts that have already authorized the execution of the transaction.
    /// * `method`: The service and method being called.
    ///
    /// Returns:
    /// * `true`: The authorizers are sufficient to authorize a transaction from the sender.
    /// * `false`: The authorizers are not sufficient to authorize a transaction from the sender.
    #[action]
    fn isAuthSys(
        sender: crate::AccountNumber,
        authorizers: Vec<crate::AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        unimplemented!()
    }

    /// Check whether a specified set of rejecter accounts are sufficient to reject (cancel) a
    /// transaction from a specified sender.
    ///
    /// * `sender`: The sender account for the transaction potentially being rejected.
    /// * `rejecters`: The set of accounts that have already authorized the rejection of the transaction.
    /// * `method`: The service and method being called.
    ///
    /// Returns:
    /// * `true`: The rejecters are sufficient to reject a transaction from the sender.
    /// * `false`: The rejecters are not sufficient to reject a transaction from the sender.
    #[action]
    fn isRejectSys(
        sender: crate::AccountNumber,
        rejecters: Vec<crate::AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        unimplemented!()
    }
}

/// All transactions enter the chain through this service
///
/// This privileged service dispatches top-level actions to other
/// services, checks TAPoS, detects duplicate transactions, and
/// checks authorizations using
/// [auth_interface](crate::services::transact::auth_interface).
///
/// Other services use it to get information about the chain,
/// current block, and head block. They also use it to call actions
/// using other accounts' authorities via
/// [runAs](crate::services::transact::Actions::runAs).
// TODO: tables
// TODO: service flags
#[crate::service(name = "transact", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::{AuthTarget, CallbackType};
    use crate::{AccountNumber, Action, Checksum256, Transaction};

    /// Only called once, immediately after the boot transaction.
    ///
    /// The subsequent transactions listed must be pushed in order, and no
    /// other transactions will be accepted until finishBoot is run.
    #[action]
    fn startBoot(bootTransactions: Vec<crate::Checksum256>) {
        unimplemented!();
    }

    /// Only called once during chain initialization
    ///
    /// This enables the auth checking system. Before this point, `transact`
    /// allows all transactions to execute without auth checks. After this point,
    /// `transact` uses
    /// [checkAuthSys](crate::services::transact::AuthActions::checkAuthSys)
    /// to authenticate top-level actions and
    /// [isAuthSys](crate::services::transact::AuthActions::isAuthSys)
    /// to authenticate uses of [runAs](Self::runAs).
    #[action]
    fn finishBoot() {
        unimplemented!()
    }

    /// Called by native code at the beginning of each block
    #[action]
    fn startBlock() {
        unimplemented!()
    }

    /// Called by RTransact to execute a transaction speculatively
    #[action]
    fn execTrx(transaction: psio::pssz::Nested<Transaction>, speculative: bool) {
        unimplemented!()
    }

    /// Sets the time between snapshots
    ///
    /// A value of 0 will disable snapshots. This is a chain-wide
    /// setting because snapshots are signed by the block producers.
    #[action]
    fn setSnapTime(seconds: u32) {
        unimplemented!()
    }

    /// Sets the most bytes of transactions a block may hold.
    ///
    /// A transaction counts for its packed size plus its proofs. A block
    /// with a single transaction is exempt. This is a consensus rule and
    /// applies from the next block.
    #[action]
    fn setMaxBlockSize(bytes: u32) {
        unimplemented!()
    }

    /// Sets the most UI events a block may emit.
    ///
    /// This is a consensus rule and applies from the next block.
    #[action]
    fn setMaxUiEvents(count: u32) {
        unimplemented!()
    }

    /// Sets the most history events a block may emit. As setMaxUiEvents.
    #[action]
    fn setMaxHistoryEvents(count: u32) {
        unimplemented!()
    }

    /// Sets how deep calls between services may nest.
    ///
    /// The depth of the chain of calls open at once below the action the
    /// node started, not the number of calls. The call that would be one
    /// deeper fails, and with it the transaction: "call depth exceeded: at
    /// most N nested calls". A write is not a call and costs no depth
    /// (gofractally/psibase#2437). From `ConfigRow::CALL_DEPTH_FLOOR` (8, which the
    /// producers' own transaction that sets it needs) to
    /// `ConfigRow::CALL_DEPTH_CEILING` (14, deeper than which a trace has no
    /// encoding); the node refuses a row outside that whoever writes it.
    /// This is a consensus rule and applies from the next transaction.
    #[action]
    fn setMaxCallDepth(depth: u32) {
        unimplemented!()
    }

    /// Sets how many distinct services one transaction may call.
    ///
    /// The count is of the distinct service names that receive a call while
    /// the transaction executes, each once at its first call
    /// (doc/consensus/service-count.md). A call to a service not yet
    /// counted, at the limit, fails and with it the transaction: "service
    /// limit exceeded: at most N services in one transaction". From
    /// `ConfigRow::SERVICES_PER_TRANSACTION_FLOOR` (16) to
    /// `ConfigRow::SERVICES_PER_TRANSACTION_CEILING` (64), and no lower than
    /// the floor plus the number of distinct services the objective
    /// callbacks name. This is a consensus rule and applies from the next
    /// transaction.
    #[action]
    fn setMaxServicesPerTransaction(count: u32) {
        unimplemented!()
    }

    /// Adds a callback that will be run whenever the trigger happens.
    /// - onTransaction is run at the end of every transaction
    /// - onBlock runs at the end of every block
    ///
    /// Objective callbacks are run by the transaction service and
    /// must have this service as the sender. If an objective callback
    /// fails, it will abort the block or transaction.
    ///
    /// Subjective callbacks are run by native and must have no sender.
    ///
    /// Callbacks are unique. `addCallback` will have no effect if an
    /// identical callback is already registered.
    ///
    /// The order in which callbacks are executed is unspecified.
    #[action]
    fn addCallback(r#type: CallbackType, objective: bool, action: Action) {
        unimplemented!()
    }
    /// Removes an existing callback
    #[action]
    fn removeCallback(r#type: CallbackType, objective: bool, action: Action) {
        unimplemented!()
    }

    /// Registers an event index service
    #[action]
    fn regEvIdx(service: crate::AccountNumber) {
        unimplemented!()
    }

    /// Run `action` using `action.sender's` authority
    ///
    /// Also adds `allowedActions` to the list of actions that `action.service`
    /// may perform on `action.sender's` behalf, for as long as this call to
    /// `runAs` is in the call stack. Use `""` for `service` in
    /// `allowedActions` to allow use of any service (danger!). Use `""` for
    /// `method` to allow any method. The caller must be able to authorize
    /// all actions in `allowedActions`.
    ///
    /// Returns the action's return value, if any.
    ///
    /// This will succeed if any of the following are true:
    /// * `get_sender() == action.sender's authService`
    /// * `action.sender` is `get_sender()` or a subaccount of `get_sender()`
    /// * The auth service of `action.sender` allows `get_sender()` to authorize the action
    /// * An existing `runAs` is currently on the call stack, `get_sender()` matches
    ///   `action.service` on that earlier call, and `action` matches
    ///   `allowedActions` from that same earlier call.
    #[action]
    fn runAs(
        action: crate::Action,
        allowedActions: Vec<crate::services::transact::ServiceMethod>,
    ) -> Vec<u8> {
        unimplemented!()
    }

    /// Returns true if all the actions can be authorized by authorizers.
    /// This does not include any of the special rules of `runAs`.
    #[action]
    fn isAuth(actions: Vec<AuthTarget>, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// Runs `action` as its sender if `authorizers` stand behind the
    /// sender for it, as `isAuth` says of them, and aborts if they do not.
    /// For a service that collects approvals and runs what was approved.
    /// Only a privileged service may call this.
    #[action]
    fn runAsAuthorized(action: Action, authorizers: Vec<AccountNumber>) -> Vec<u8> {
        unimplemented!()
    }

    /// Checks authorization for the sender of the first action
    #[action]
    fn checkFirstAuth(id: Checksum256, transaction: Transaction) -> bool {
        unimplemented!()
    }

    /// Enable/disable resource monitoring
    #[action]
    fn resMonitoring(enable: bool) {
        unimplemented!()
    }

    /// Returns true if resource monitoring is enabled
    #[action]
    fn isResMonitoring() -> bool {
        unimplemented!()
    }

    /// Marks what is stored from here on as the system's own, not the
    /// transaction's payer's (`enable`), until it is called again with
    /// `false` or the transaction's last action returns
    /// (gofractally/psibase#2437): accounted on the capacity curve and
    /// charged to nobody. Callable only by the VirtualServer service.
    #[action]
    fn systemWrite(enable: bool) {
        unimplemented!()
    }

    /// Indicates whether the caller has outstanding work
    ///
    /// All outstanding work must be completed by the end of the
    /// transaction or the transaction will fail. This is useful
    /// for implementing paired actions that need to run in
    /// the same transaction.
    #[action]
    fn setWork(work: bool) {
        unimplemented!()
    }

    /// Get the currently executing transaction
    #[action]
    fn getTransaction() -> crate::Transaction {
        unimplemented!()
    }

    /// Whether the action now running, sent by `account` to the service
    /// that calls this, runs under the authority of `account`'s owner
    /// (gofractally/psibase#2593): a top-level action approved with
    /// `OWNER_FLAG`, one the manager approved for an account with no owner
    /// set, or the action of a `runAs` the owner stands behind. Answered
    /// from memory, with one read only for an action the manager approved.
    #[action]
    fn authorizedAsOwner(account: crate::AccountNumber) -> bool {
        unimplemented!()
    }

    /// Returns true if executing a transaction
    #[action]
    fn isTransaction() -> bool {
        unimplemented!()
    }

    /// Get the current block header
    #[action]
    fn currentBlock() -> crate::BlockHeader {
        unimplemented!()
    }

    /// Get the head block header
    ///
    /// This is *not* the currently executing block.
    /// See [currentBlock](Self::currentBlock).
    #[action]
    fn headBlock() -> crate::BlockHeader {
        unimplemented!()
    }

    /// Returns the tapos `refBlockIndex` and `refBlockSuffix`
    /// for the head block.
    #[action]
    fn headTapos() -> (u8, u32) {
        unimplemented!();
    }

    /// Emitted at the start of each block
    #[event(history, public)]
    fn blockStart(blockNum: crate::BlockNum, blockTime: crate::BlockTime) {
        unimplemented!()
    }

    /// A transaction was applied: to the accounts its top-level actions
    /// were sent as, and nobody else
    #[event(history)]
    fn applied(who: crate::Audience, id: crate::Checksum256) {
        unimplemented!()
    }
}

// TODO: inline functions in Transact.hpp

/// For an auth service, in an action that changes the settings an account
/// has with it: aborts unless the action, sent by the account to this
/// service, runs under the authority of the account's owner
/// (`transact::authorizedAsOwner`). One call of `transact`; a database
/// read only for an action the manager approved. (C++:
/// `SystemService::requireOwnerAuthority`.)
pub fn require_owner_authority() {
    use crate::service::ServiceWrapper;
    let account = crate::get_sender();
    if !Wrapper::call().authorizedAsOwner(account) {
        crate::abort_message(&format!(
            "this action needs the authority of the owner of {}",
            account
        ));
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
