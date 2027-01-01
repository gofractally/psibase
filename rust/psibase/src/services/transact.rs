use crate::AccountNumber;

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

/// What a node's own gateway tells Transact of a transaction that came to
/// the node over HTTP and is in no block yet
///
/// It is the last, optional argument of
/// [checkFirstAuth](crate::services::transact::Actions::checkFirstAuth)
/// and [execTrx](crate::services::transact::Actions::execTrx). A caller
/// that names one says by that alone that a node's gateway asks: Transact
/// then sets `GATEWAY_FLAG` in every question it asks an auth service for
/// that transaction, and passes `signedIn` on with it.
/// A gateway that names nobody is not no gateway: the record is packed
/// either way, and an account that is left to its host is refused.
///
/// A caller that names none is answered as before, byte for byte. The
/// entry a block's transactions are applied through takes no such
/// argument, so nothing in a block is asked about with it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[allow(non_snake_case)]
pub struct Gateway {
    /// The account whose sign-in the request carries, or none
    pub signedIn: Option<AccountNumber>,
}

/// What [callFrame](crate::services::transact::Actions::callFrame) answers
/// the service that asks it, about the action now running in that
/// service.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CallFrame {
    /// The action is one of the transaction's own actions: `transact`
    /// called it from the transaction's list, after the check of its
    /// sender.
    pub top: bool,
    /// The action is the one an owner's entry runs
    /// ([asOwner](crate::services::transact::Actions::asOwner)), for
    /// this account, which is its sender.
    pub owner: Option<AccountNumber>,
}

/// Authenticate actions
///
/// [transact](crate::services::transact::Actions)
/// calls into auth services using `auth_interface` to authenticate
/// senders of top-level actions and uses of
/// [runAs](crate::services::transact::Actions::runAs).
///
/// A top-level action whose sender is a sub-account is held to the
/// account the sub-account was when the question was asked: where the
/// auth service, the `authSequence` or the `state` of its row is other
/// after `checkAuthSys` returned than before it was called, the action
/// is refused ("subaccount authority changed"). An auth service that
/// changes the account it decides for while it is asked has decided
/// nothing.
///
/// A top-level action whose sender is a sub-account that acts as its
/// primary account (bit 1 of the `state` of its row, set by the primary:
/// `accounts::setActAs`) is run WITH THE PRIMARY ACCOUNT AS ITS SENDER,
/// where all of this holds. The order is the order of the list, and the
/// first that does not hold is the refusal:
///
/// 1. the primary has a row and is not held ("delegation unavailable");
/// 2. the action is not one of the `accounts` service, nor of a service
///    that can itself act as another account: one whose code holds the
///    privilege (`CodeRow::IS_PRIVILEGED`, by which the node lets a
///    service call another as any sender), as `setcode`, `staged-tx` and
///    `transact` do ("a sub-account that acts as its primary cannot call
///    accounts or a service that can act as any account"). An action
///    sent by a sub-account as its primary never reaches a service that
///    can itself act as another account, nor the accounts service: such
///    a service would do as the primary what is refused here. So a
///    sub-account acting as its primary can never give the primary
///    code: every action to a privileged service is refused. The rule
///    is by what a service can do, and a service that is given the
///    privilege is under it from then on. Nobody is asked about these;
/// 3. who decides for the sub-account says yes: `checkAuthSys`, asked
///    about the sub-account as for every sender;
/// 4. who decides for the PRIMARY (`accounts::decider`) says that the
///    primary's own word is enough for the action: `isAuthSys(primary,
///    [primary], the action's service and method)`, the question the
///    acceptance of a staged transaction asks ("the primary's auth
///    service does not let a sub-account do this as the primary"). So an
///    auth service that answers `isAuthSys` says by that answer, too,
///    what a sub-account may do as an account of its own: what it keeps
///    for the account's keys, and everything while it holds the account
///    back, is a no. (A service that itself looks for its sender's keys
///    among the claims of the transaction, as `auth-sig` and `auth-multi`
///    do where an account changes a record that is in force for it,
///    refuses such a call without the question too: the claims are those
///    of the sub-account's transaction, which has a key of the primary
///    only where one signs it as well. An action that takes its sender's
///    word has this question alone between it and the sub-account:
///    `auth-delg`'s `setOwner`; `auth-sig`'s `setKeys`, and
///    `auth-multi`'s `setRecord` and `setDefiner`, for an account that
///    is not under that service; `setDefiner` as an account's definer
///    sends it; `auth-dyn`'s `set_mgmt`, which an account sends for its
///    first manager and its manager after. `auth-sig` and `auth-multi`
///    keep each of these for control, and answer no. So has the stop of
///    an owner that is paused or frozen, for an account it owns. A
///    pause of the primary itself moves its number, which takes the bit
///    from its sub-accounts: `accounts::ACTS_AS_PRIMARY`.) The call has
///    three members, as
///    the other callers
///    of `isAuthSys` make it; a service that declares two reads the
///    first two and is asked about every action alike;
/// 5. both rows, the sub-account's and the primary's, are after both
///    questions what they were before the first ("subaccount authority
///    changed"), whichever service changed one.
///
/// An action that `runAs` runs, an action a service calls (a staged
/// transaction's among them) and a question that runs nothing
/// (`checkFirstAuth`) are the sub-account's own: the primary's name is
/// taken nowhere else, and the primary's auth service is asked nowhere
/// else. So `checkFirstAuth` can say yes to a transaction of such a
/// sub-account that is then refused when it is applied: it asks who
/// decides for the sub-account, and nothing of the list above.
///
/// What a primary gives by the bit is said where it sets it
/// (`accounts::setActAs`): a sub-account that acts as its primary does
/// what the primary's active key can do, in other accounts' records too.
/// The primary is told nothing of it: that a transaction was applied is
/// said to the account that sent it (the sub-account), and the action's
/// trace names the primary.
///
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

    /// A node's own gateway asks.
    ///
    /// With this flag a caller says that the question is asked at a
    /// door of this node, and not for a block. Three callers set it:
    /// Transact, for a transaction that came to this node over HTTP
    /// and is in no block yet (`checkFirstAuth` and `execTrx`, where a
    /// gateway is named); `r-transact`, for a request to sign in
    /// (`POST /login`); and `x-keys`, where a service of the node asks
    /// as an account (`askAs`). Transact never sets it for a
    /// transaction in a block, nor for one received from another node.
    ///
    /// The flag is the caller's word and no more. ANYBODY may send
    /// `checkAuthSys` to an auth service as an action, with this flag
    /// and with any `signedIn`, and that action runs in a block. So an
    /// auth service answers from chain state and its arguments alone,
    /// whether or not the flag is set, and reads nothing of the node's
    /// own under it: a service that did would give a block one result
    /// on one node and another on the next. (The tests of the gateway
    /// check send exactly that action in a block: `asked_each_way` in
    /// rust/node/psinode-native/tests/system_services.rs.)
    ///
    /// Most auth services take no notice of it: a key decides
    /// everywhere. A service that leaves an account to the node that
    /// hosts it answers by it. A service that passes the question on
    /// to another account's service passes the flag on unchanged.
    pub const GATEWAY_FLAG: u32 = 0x2000_0000;

    /// Authenticate a top-level action or a `runAs` action
    ///
    /// * `flags`:          0 or more of the flag constants or'ed
    ///                     together.
    /// * `sender`:         The sender being requested for the action
    /// * `action`:         Action to authenticate
    /// * `claims`:         Claims in transaction (e.g. public keys)
    /// * `signedIn`:       The account whose sign-in the request
    ///                     carries, where a node's own gateway asks
    ///                     (`GATEWAY_FLAG`); otherwise none
    ///
    /// `signedIn` is the last argument and optional. A call that names
    /// nobody is, byte for byte, the call as it was before the argument,
    /// and an auth service that does not declare it reads the other
    /// four: only a service that answers by a sign-in declares it. A
    /// caller names it, as none where it has no sign-in to pass on.
    ///
    /// A YES BECAUSE OF `signedIn` NEEDS A YES WITH NO BIT. A block is
    /// applied with no gateway. So an auth service may answer yes
    /// because of `signedIn` only where its answer to the same question
    /// with no `GATEWAY_FLAG` is also yes: the bit and the sign-in only
    /// ever turn a yes into a no (as `auth-any` does for an account
    /// that is left to its host). A service that said yes at a gateway
    /// and no in a block would have a node let in what the block then
    /// refuses. And whoever sets the bit and names a sign-in of his
    /// choosing is then told nothing he would not be told with no bit.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: crate::AccountNumber,
        action: crate::ServiceMethod,
        claims: Vec<crate::Claim>,
        signedIn: Option<crate::AccountNumber>,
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

    /// Whether this service, as the auth service of the sub-account
    /// `child`, takes it that `child` acts as its primary account
    /// `parent`: that what it says yes to for `child` is then done as
    /// `parent`.
    ///
    /// Called by Accounts (`setActAs`), when the primary account sets the
    /// bit, and only then. Only `true` is a yes. An auth service that was
    /// not written for it does not have the action, and the call fails:
    /// no auth service needs to add it. A service that answers `true`
    /// says yes, from then on, to actions that are run as another
    /// account than the one it is asked about: it has to hold each
    /// answer to the chain, the sub-account, its primary, the
    /// sub-account's `authSequence` and the whole action, and say no to
    /// everything it was not written to let through.
    #[action]
    fn canActAsSys(child: crate::AccountNumber, parent: crate::AccountNumber) -> bool {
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
    use super::{AuthTarget, CallFrame, CallbackType, Gateway};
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
    ///
    /// * `gateway`: what the node's gateway tells of the transaction,
    ///   where it came to this node over HTTP ([Gateway]); otherwise
    ///   none. With one, every sender's auth service is asked with
    ///   `GATEWAY_FLAG` and the gateway's `signedIn`.
    ///
    /// `gateway` is the last argument and optional: a call that names
    /// none is, byte for byte, the call as it was before the argument.
    #[action]
    fn execTrx(
        transaction: psio::pssz::Nested<Transaction>,
        speculative: bool,
        gateway: Option<Gateway>,
    ) {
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
    /// * `get_sender()` decides for `action.sender` (`accounts::decider`)
    /// * `action.sender` is `get_sender()`, or a subaccount of it that is not held
    /// * The service that decides for `action.sender` allows `get_sender()` to authorize the action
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

    /// Runs `action` by the word of its sender's owner, and returns
    /// what it returns.
    ///
    /// For an account that has a key as its owner
    /// (`accounts::ownerOf`). The sender's auth service is not asked
    /// about this action, whatever it would answer: the transaction
    /// carries the owner's claim instead, with the same 32 bytes of its
    /// checker's code hash and the same bytes of the key, so the owner's
    /// key has signed the transaction (`accounts::ownerAuth`).
    ///
    /// The owner of an account so takes it back from an auth service
    /// that refuses. In one transaction, each action through `asOwner`,
    /// it writes the account's record at the auth service it moves the
    /// account to (`auth-sig::setKeys`), removes or replaces the code
    /// the account runs (`setcode::setCode`), and then switches
    /// (`accounts::setAuthServ`). `asOwner(accounts::setAuthServ(..))`
    /// alone leaves the account to whoever wrote the record that service
    /// keeps for it, or gave it its code.
    ///
    /// Refused unless all of these hold. While the chain checks no
    /// action's authority (as it boots), it does not ask the last two:
    /// * it is one of the transaction's own actions, called by nobody
    /// * `action.sender` is the sender of `asOwner`
    /// * that account has an owner, whose claim the transaction carries
    /// * that account is not held (`accounts::freeze`) nor frozen by its owner
    ///
    /// A sub-account that acts as its primary account does not reach
    /// it, whatever its transaction carries: no action of this service
    /// is run on such a send.
    ///
    /// The service `action` is sent to learns that it runs for the
    /// owner from [callFrame](Self::callFrame). What that service calls
    /// in turn runs as any call does.
    #[action]
    fn asOwner(action: Action) -> Vec<u8> {
        unimplemented!()
    }

    /// Tells the service that asks about the action now running in it
    /// ([CallFrame]): whether it is one of the transaction's own
    /// actions (`top`), or the action an owner's entry runs and for
    /// which account (`owner`). Neither for a call made by a service,
    /// and neither for an action run through [runAs](Self::runAs), also
    /// one run under an owner's entry. For an action that a sub-account
    /// sent as its primary account (`accounts::setActAs`) the answer is
    /// `top` and no `owner`, and the service sees the primary as the
    /// sender: nothing tells it that a sub-account sent the action.
    ///
    /// The answer is by the service that asks, not by the call: a
    /// service that lets itself be called again while such an action
    /// runs in it is answered the same in the deeper call. So a service
    /// does not call this itself: it asks `psibase_service::call_frame`,
    /// which answers this for the service's outermost running action
    /// and neither for a deeper one.
    #[action]
    fn callFrame() -> CallFrame {
        unimplemented!()
    }

    /// Returns true if all the actions can be authorized by authorizers.
    /// This does not include any of the special rules of `runAs`.
    #[action]
    fn isAuth(actions: Vec<AuthTarget>, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// Checks authorization for the sender of the first action
    ///
    /// * `gateway`: what the node's gateway tells of the transaction,
    ///   where it came to this node over HTTP ([Gateway]); otherwise
    ///   none. With one, the sender's auth service is asked with
    ///   `GATEWAY_FLAG` and the gateway's `signedIn`.
    ///
    /// `gateway` is the last argument and optional: a call that names
    /// none is, byte for byte, the call as it was before the argument.
    ///
    /// ANYBODY MAY ASK, with any gateway: this is a question. It stores
    /// nothing and its answer lets nothing through; a caller that names
    /// a sign-in nobody made learns what that account's auth service
    /// would answer, which anybody can ask that service itself.
    #[action]
    fn checkFirstAuth(id: Checksum256, transaction: Transaction, gateway: Option<Gateway>) -> bool {
        unimplemented!()
    }

    /// Names the service that bills, or none (gofractally/psibase#3467).
    ///
    /// While one is named, this service tells it of every transaction
    /// in two calls (`startTransaction` and `endTransaction`: the
    /// interface of `services::billing`, sent to the account named
    /// here), and takes `setTransactionLimits` from it alone. While none
    /// is named it makes none of these calls and stores nothing for
    /// them: a chain that never sends this has no billing.
    ///
    /// NO BILLING SERVICE IS CALLED AT A BLOCK'S START
    /// (gofractally/psibase#3478), and none in THE ONE TRANSACTION THAT
    /// NAMES THE BILLING SERVICE: a transaction of exactly this one
    /// action, sent by `transact`. So a billing service that ABORTS IN
    /// ITS CALLS OR HAS NO CODE stops no block, and the transaction that
    /// takes it away is not stopped by it. (One that DOES NOT RETURN
    /// from a call is not held by this: the run in which the queue asks
    /// it has no time limit in either node program, and a limit a
    /// billing service sets has no upper bound.
    /// gofractally/psibase#3507.) That transaction
    /// is a transaction in everything else: its authority is checked,
    /// the default run limit is armed for it, it is recorded as applied,
    /// and the service it names is started.
    ///
    /// THE WAY OUT ON A BOOTED CHAIN IS THAT ONE TRANSACTION, SIGNED BY
    /// ENOUGH PRODUCERS. There `transact` answers to `root`, and `root`
    /// to the producers' strong threshold: the transaction carries the
    /// claims of that many producers' own accounts. A PROPOSAL IS NOT A
    /// WAY OUT: a proposal's own transactions are billed, and are
    /// stopped by the service they mean to remove.
    ///
    /// The sender must be `transact` itself. No service turns itself on.
    ///
    /// THE FIRST CALL. A service that is named is called here, once, in
    /// this action, after the row is written: `startBilling`, the start
    /// action of the billing interface, with the block it is started in.
    /// What a billing service is called with, and what it must hold its
    /// start to, is listed in one place: `services::billing`. If the
    /// start action aborts the set fails with it. In a transaction that
    /// is ended with the service (one that holds this action beside
    /// others), what the transaction stored up to the return of the start
    /// action is not told at its end, and what it stores after is; its
    /// `cpuNs` is 0, for the service was not started in it. THE ONE
    /// TRANSACTION above has no end. The record of its application is
    /// written before its
    /// action runs, so a service that counts what the chain holds in its
    /// start has counted it; what the transaction stores after the start
    /// has returned (its tail, after the action) is told to nobody.
    ///
    /// None calls nobody. A set from one service to another calls the new
    /// one only. A set that names the service that is set already changes
    /// nothing and calls nobody.
    ///
    /// THE NULL ACCOUNT SAYS NONE, and is the one form of it, here and in
    /// what `getBillingService` answers: it takes the row away, and no
    /// row is kept that names nobody.
    #[action]
    fn setBillingService(service: AccountNumber) {
        unimplemented!()
    }

    /// The service that bills, or the null account where none is named
    #[action]
    fn getBillingService() -> AccountNumber {
        unimplemented!()
    }

    /// Sets the default run limit, in nanoseconds
    /// (gofractally/psibase#3471).
    ///
    /// THE DEFAULT RUN LIMIT is the time the run of a transaction is
    /// given. This service arms it (the host call `setMaxCpuTime`, which
    /// costs a block nothing) for every transaction whose authority it
    /// checks, before that check, with or without a billing service: not
    /// for the transactions of a chain's first block, nor for the node's
    /// own transaction at the start of a block. A billing service that is
    /// named (`setBillingService`) may set another limit for a
    /// transaction it is started with (its answer to `startTransaction`,
    /// and `setTransactionLimits`), longer or shorter; the limit set last
    /// holds.
    ///
    /// It is 200,000,000 (200 ms) until this is sent. The sender must be
    /// `transact` itself. A limit under 50,000,000 (50 ms) is refused:
    /// the transaction that sets it again runs under it too.
    ///
    /// The limit acts only where a block is being produced and is no rule
    /// of blocks: a node that applies a block applies none.
    #[action]
    fn setRunLimit(nanoseconds: u64) {
        unimplemented!()
    }

    /// The default run limit, in nanoseconds
    #[action]
    fn getRunLimit() -> u64 {
        unimplemented!()
    }

    /// THE ONE CALL BACK OF A BILLING SERVICE: sets the limits of the
    /// transaction being run, in the place of those the service answered
    /// `startTransaction` with (`services::billing`). An absent `runNs`
    /// is the default run limit again. The limit acts only where a block
    /// is being produced (issue gofractally/psibase#2217 is what it
    /// serves: a limit raised in the middle of a transaction, after a
    /// purchase).
    ///
    /// REFUSED with `Wrong sender` for every sender but the service this
    /// transaction was started with: not the service the row names where
    /// the transaction was not started with it (a boot's transaction, the
    /// one transaction that names the billing service, a service named
    /// by an action of this transaction), and nobody where none is
    /// named. REFUSED with `no transaction was started` outside the
    /// stretch between the return of `startTransaction` and the call of
    /// `endTransaction`: from inside either of those two calls.
    ///
    /// No value is refused. THE ANSWER IS THE LIMITS IN FORCE after the
    /// call, `runNs` always named.
    #[action]
    fn setTransactionLimits(
        limits: crate::services::billing::TransactionLimits,
    ) -> crate::services::billing::TransactionLimits {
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

    /// What a signer reads before it signs: the block to name, with its
    /// whole id, the head's time and the pair its budget is counted in
    /// ([`crate::SigningHead`]).
    #[action]
    fn signingHead() -> crate::SigningHead {
        unimplemented!()
    }

    /// Emitted at the start of each block
    #[event(history, public)]
    fn blockStart(blockNum: crate::BlockNum, blockTime: crate::BlockTime) {
        unimplemented!()
    }

    /// A transaction was applied: to the accounts its top-level actions
    /// were sent as, and nobody else. An event names at most 64 accounts:
    /// a transaction with more distinct senders is announced with one
    /// event for each 64 of them, in action order, each with the same id,
    /// so every sender is in exactly one (gofractally/psibase#2720).
    #[event(history)]
    fn applied(who: crate::Audience, id: crate::Checksum256) {
        unimplemented!()
    }
}

// TODO: inline functions in Transact.hpp

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
